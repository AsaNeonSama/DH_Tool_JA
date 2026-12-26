//! Noise_NK-inspired hybrid `X25519` + `HKDF-SHA256` + `ChaCha20-Poly1305` cryptography for `DHV3`.

use std::sync::atomic::{AtomicU64, Ordering};

use chacha20poly1305::aead::AeadInOut;
use chacha20poly1305::{ChaCha20Poly1305, KeyInit, Nonce, Tag};
use hkdf::Hkdf;
use sha2::{Digest, Sha256, Sha512};
use subtle::ConstantTimeEq;
use x25519_dalek::{PublicKey, SharedSecret, StaticSecret};
use zeroize::{Zeroize, Zeroizing};

use crate::codec::{
    copy_into, decode_data_header, decode_inner_message, decode_outer_header,
    encode_inner_bye_into, encode_inner_keepalive_into, encode_inner_message_into,
    encode_inner_peer_map_into, encode_inner_voice_frame_into, read_u16_le, read_u32_le,
    validate_peer_slot, validate_uid_bytes, write_common_header,
};
use crate::consts::{
    AEAD_KEY_LEN, AEAD_NONCE_LEN, AEAD_TAG_LEN, COUNTER_FIRST_DATA, COUNTER_HELLO_ACK,
    COUNTER_REKEY_LIMIT, DATA_HEADER_LEN, DATA_OVERHEAD_LEN, HANDSHAKE_NONCE_LEN,
    HELLO_ACK_AAD_LEN, HELLO_ACK_PLAINTEXT_LEN, HELLO_ACK_TOTAL_LEN, HELLO_INIT_AAD_LEN,
    LABEL_HKDF_SALT, LABEL_HS_TRANSCRIPT, LABEL_INIT_INFO, LABEL_KEY_C2S, LABEL_KEY_S2C,
    LABEL_SERVER_NONCE, MATCH_SALT_LEN, MAX_DATA_PLAINTEXT_SIZE, MAX_PACKET_SIZE, MAX_UID_LEN,
    OFFSET_DATA_COUNTER, OFFSET_DATA_SESSION_ID, OFFSET_HELLO_ACK_SESSION_ID, OFFSET_HS_EPH_PUB,
    OFFSET_HS_NONCE, PSK_LEN, REPLAY_WINDOW_SIZE, SHA512_DIGEST_LEN, X25519_KEY_LEN,
};
use crate::structs::{
    ClientHandshakeState, ClientPinnedIdentity, DerivedSessionKeys, Dhv3DataHeader, Dhv3Message,
    Dhv3OuterHeader, HandshakeKeyInputs, PacketDirection, PacketKind, ParsedHelloInit,
    PeerMapEntry, ProtoError, ReplayWindow, ServerStaticIdentity, SessionRx, SessionTx,
};

/// Fills `dst` from the operating system CSPRNG (`BCryptGenRandom` on Windows).
fn fill_os_random(dst: &mut [u8]) {
    if let Err(err) = getrandom::fill(dst) {
        panic!("operating system CSPRNG failed: {err}");
    }
}

/// Fills a 16-byte buffer from the operating system CSPRNG (`BCryptGenRandom` on Windows).
#[must_use]
pub fn random_bytes_16() -> [u8; 16] {
    let mut out: [u8; 16] = [0u8; 16];
    fill_os_random(&mut out);
    out
}

/// Generates a random non-zero 32-bit `session_id` from the operating system CSPRNG.
#[must_use]
pub fn random_nonzero_session_id() -> u32 {
    loop {
        let mut raw: [u8; 4] = [0u8; 4];
        fill_os_random(&mut raw);
        let candidate: u32 = u32::from_le_bytes(raw);
        if candidate != 0 {
            return candidate;
        }
    }
}

/// Computes the 64-byte `SHA-512` fingerprint of a 32-byte `X25519` public key.
#[must_use]
pub fn compute_pubkey_sha512(public_key: &[u8; X25519_KEY_LEN]) -> [u8; SHA512_DIGEST_LEN] {
    let mut hasher: Sha512 = Sha512::new();
    hasher.update(public_key);
    let digest: [u8; SHA512_DIGEST_LEN] = hasher.finalize().into();
    digest
}

/// Verifies a pinned server public key against its embedded `SHA-512` fingerprint in constant time.
pub fn verify_pinned_identity(identity: &ClientPinnedIdentity) -> Result<(), ProtoError> {
    if identity.public_key.iter().all(|byte: &u8| *byte == 0) {
        return Err(ProtoError::InvalidKeyMaterial);
    }
    let computed: [u8; SHA512_DIGEST_LEN] = compute_pubkey_sha512(&identity.public_key);
    if bool::from(computed.ct_eq(&identity.sha512_fingerprint)) {
        Ok(())
    } else {
        Err(ProtoError::FingerprintMismatch)
    }
}

/// Builds a 96-bit (`12 B`) `ChaCha20-Poly1305` nonce: `dir_byte[1] || session_id[0..3] || counter_le[8]`.
#[must_use]
pub fn build_aead_nonce(
    direction: PacketDirection,
    session_id: u32,
    counter: u64,
) -> [u8; AEAD_NONCE_LEN] {
    let sid_bytes: [u8; 4] = session_id.to_le_bytes();
    let ctr_bytes: [u8; 8] = counter.to_le_bytes();
    [
        direction.as_u8(),
        sid_bytes[0],
        sid_bytes[1],
        sid_bytes[2],
        ctr_bytes[0],
        ctr_bytes[1],
        ctr_bytes[2],
        ctr_bytes[3],
        ctr_bytes[4],
        ctr_bytes[5],
        ctr_bytes[6],
        ctr_bytes[7],
    ]
}

/// Performs an `X25519` Diffie-Hellman exchange and rejects low-order all-zero outputs.
fn x25519_dh_checked(
    secret_bytes: &[u8; X25519_KEY_LEN],
    peer_public_bytes: &[u8; X25519_KEY_LEN],
) -> Result<Zeroizing<[u8; X25519_KEY_LEN]>, ProtoError> {
    let secret: StaticSecret = StaticSecret::from(*secret_bytes);
    let peer_public: PublicKey = PublicKey::from(*peer_public_bytes);
    let shared: SharedSecret = secret.diffie_hellman(&peer_public);
    if !shared.was_contributory() {
        return Err(ProtoError::InvalidKeyMaterial);
    }
    Ok(Zeroizing::new(shared.to_bytes()))
}

/// Derives the single-use `HelloInit` 0-RTT AEAD key (`k_init`) from `DH(C_eph, S_static)`.
fn derive_hello_init_key(
    dh1_shared: &[u8; X25519_KEY_LEN],
    client_nonce: &[u8; HANDSHAKE_NONCE_LEN],
    server_static_pub: &[u8; X25519_KEY_LEN],
    client_eph_pub: &[u8; X25519_KEY_LEN],
    psk: &[u8; PSK_LEN],
) -> Result<Zeroizing<[u8; AEAD_KEY_LEN]>, ProtoError> {
    let hk: Hkdf<Sha256> = Hkdf::<Sha256>::new(Some(client_nonce), dh1_shared);
    let mut info_hasher: Sha256 = Sha256::new();
    info_hasher.update(LABEL_INIT_INFO);
    info_hasher.update(server_static_pub);
    info_hasher.update(client_eph_pub);
    info_hasher.update(psk);
    let info_digest: [u8; 32] = info_hasher.finalize().into();

    let mut key_bytes: Zeroizing<[u8; AEAD_KEY_LEN]> = Zeroizing::new([0u8; AEAD_KEY_LEN]);
    hk.expand(&info_digest, key_bytes.as_mut())
        .map_err(|_err: hkdf::InvalidLength| ProtoError::InvalidKeyMaterial)?;
    Ok(key_bytes)
}

/// Derives independent directional `(k_c2s, k_s2c)` AEAD keys via dual-DH `HKDF-SHA256`.
fn derive_session_keys(inputs: &HandshakeKeyInputs<'_>) -> Result<DerivedSessionKeys, ProtoError> {
    let mut salt_hasher: Sha256 = Sha256::new();
    salt_hasher.update(LABEL_HKDF_SALT);
    salt_hasher.update(inputs.client_nonce);
    salt_hasher.update(inputs.server_nonce);
    salt_hasher.update(inputs.psk);
    let salt: [u8; 32] = salt_hasher.finalize().into();

    let mut ikm: Zeroizing<[u8; X25519_KEY_LEN * 2]> = Zeroizing::new([0u8; X25519_KEY_LEN * 2]);
    ikm[..X25519_KEY_LEN].copy_from_slice(inputs.dh1_shared);
    ikm[X25519_KEY_LEN..].copy_from_slice(inputs.dh2_shared);

    let hk: Hkdf<Sha256> = Hkdf::<Sha256>::new(Some(&salt), ikm.as_ref());

    let mut transcript_hasher: Sha256 = Sha256::new();
    transcript_hasher.update(LABEL_HS_TRANSCRIPT);
    transcript_hasher.update(inputs.server_static_pub);
    transcript_hasher.update(inputs.client_eph_pub);
    transcript_hasher.update(inputs.client_nonce);
    transcript_hasher.update(inputs.server_eph_pub);
    transcript_hasher.update(inputs.server_nonce);
    transcript_hasher.update(inputs.session_id.to_le_bytes());
    let transcript_hash: [u8; 32] = transcript_hasher.finalize().into();

    let mut client_to_server_key: [u8; AEAD_KEY_LEN] = [0u8; AEAD_KEY_LEN];
    let mut server_to_client_key: [u8; AEAD_KEY_LEN] = [0u8; AEAD_KEY_LEN];
    hk.expand_multi_info(
        &[LABEL_KEY_C2S, &transcript_hash],
        &mut client_to_server_key,
    )
    .map_err(|_err: hkdf::InvalidLength| ProtoError::InvalidKeyMaterial)?;
    hk.expand_multi_info(
        &[LABEL_KEY_S2C, &transcript_hash],
        &mut server_to_client_key,
    )
    .map_err(|_err: hkdf::InvalidLength| ProtoError::InvalidKeyMaterial)?;

    Ok(DerivedSessionKeys {
        client_to_server_key,
        server_to_client_key,
    })
}

/// Derives a fresh 16-byte per-connection `server_nonce` binding both `match_salt` and OS CSPRNG.
fn derive_server_nonce(match_salt: &[u8; MATCH_SALT_LEN]) -> [u8; HANDSHAKE_NONCE_LEN] {
    let conn_rand: [u8; HANDSHAKE_NONCE_LEN] = random_bytes_16();
    let mut hasher: Sha256 = Sha256::new();
    hasher.update(LABEL_SERVER_NONCE);
    hasher.update(match_salt);
    hasher.update(conn_rand);
    let digest: [u8; 32] = hasher.finalize().into();
    let mut out: [u8; HANDSHAKE_NONCE_LEN] = [0u8; HANDSHAKE_NONCE_LEN];
    out.copy_from_slice(&digest[..HANDSHAKE_NONCE_LEN]);
    out
}

impl ServerStaticIdentity {
    /// Generates a brand-new random `X25519` static identity using OS CSPRNG.
    #[must_use]
    pub fn generate() -> Self {
        let mut raw_secret: Zeroizing<[u8; X25519_KEY_LEN]> = Zeroizing::new([0u8; X25519_KEY_LEN]);
        fill_os_random(raw_secret.as_mut());
        Self::from_secret_bytes(*raw_secret)
    }

    /// Constructs a [`ServerStaticIdentity`] from raw 32-byte secret key material.
    #[must_use]
    pub fn from_secret_bytes(mut raw_secret: [u8; X25519_KEY_LEN]) -> Self {
        let secret: StaticSecret = StaticSecret::from(raw_secret);
        raw_secret.zeroize();
        let public: PublicKey = PublicKey::from(&secret);
        Self {
            secret_bytes: secret.to_bytes(),
            public_bytes: public.to_bytes(),
        }
    }

    /// Unmasks an at-rest XOR-masked server static private key and verifies its derived public key
    /// matches `expected_public` in constant time.
    pub fn from_masked_bytes(
        masked_secret: &[u8; X25519_KEY_LEN],
        mask: &[u8; X25519_KEY_LEN],
        expected_public: &[u8; X25519_KEY_LEN],
    ) -> Result<Self, ProtoError> {
        let mut unmasked: Zeroizing<[u8; X25519_KEY_LEN]> = Zeroizing::new([0u8; X25519_KEY_LEN]);
        for idx in 0..X25519_KEY_LEN {
            unmasked[idx] = masked_secret[idx] ^ mask[idx];
        }
        let identity: Self = Self::from_secret_bytes(*unmasked);
        if bool::from(identity.public_bytes.ct_eq(expected_public)) {
            Ok(identity)
        } else {
            Err(ProtoError::InvalidKeyMaterial)
        }
    }

    /// Returns the 32-byte `X25519` static public key.
    #[must_use]
    pub const fn public_key(&self) -> &[u8; X25519_KEY_LEN] {
        &self.public_bytes
    }

    /// Computes the pinned [`ClientPinnedIdentity`] (`public_key` + `SHA-512` fingerprint)
    /// corresponding to this server identity.
    #[must_use]
    pub fn to_client_pinned(&self) -> ClientPinnedIdentity {
        ClientPinnedIdentity {
            public_key: self.public_bytes,
            sha512_fingerprint: compute_pubkey_sha512(&self.public_bytes),
        }
    }

    /// Returns the raw 32-byte secret key bytes wrapped in [`Zeroizing`] (for offline key export only).
    #[must_use]
    pub fn export_secret_bytes_zeroizing(&self) -> Zeroizing<[u8; X25519_KEY_LEN]> {
        Zeroizing::new(self.secret_bytes)
    }
}

impl ReplayWindow {
    /// Creates an empty replay window expecting packet counters `>= 1`.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            initialized: false,
            highest: 0,
            bitmap: 0,
        }
    }

    /// Non-mutating pre-AEAD check returning `true` if `counter` is within the valid replay window.
    ///
    /// Rejects `counter == 0` (reserved for `HelloAck`), packets older than `highest - 63`,
    /// and counters already marked seen in the 64-bit bitmap.
    #[must_use]
    pub const fn is_acceptable(&self, counter: u64) -> bool {
        if counter < COUNTER_FIRST_DATA {
            return false;
        }
        if !self.initialized || counter > self.highest {
            return true;
        }
        let diff: u64 = self.highest - counter;
        if diff >= REPLAY_WINDOW_SIZE {
            return false;
        }
        (self.bitmap & (1u64 << diff)) == 0
    }

    /// Advances the sliding replay window after `ChaCha20-Poly1305` verification succeeds.
    pub fn accept(&mut self, counter: u64) {
        if counter < COUNTER_FIRST_DATA {
            return;
        }
        if !self.initialized {
            self.initialized = true;
            self.highest = counter;
            self.bitmap = 1u64;
            return;
        }
        if counter > self.highest {
            let shift: u64 = counter - self.highest;
            if shift >= REPLAY_WINDOW_SIZE {
                self.bitmap = 1u64;
            } else {
                self.bitmap = (self.bitmap << shift) | 1u64;
            }
            self.highest = counter;
        } else {
            let diff: u64 = self.highest - counter;
            if diff < REPLAY_WINDOW_SIZE {
                self.bitmap |= 1u64 << diff;
            }
        }
    }

    /// Returns the highest authenticated counter accepted so far (`0` if none yet).
    #[must_use]
    pub const fn highest_counter(&self) -> u64 {
        self.highest
    }
}

/// Starts a client-side `Noise_NK` `DHV3` handshake, writing an encrypted `HelloInit` datagram
/// into `out` and returning `(handshake_state, wire_len)`.
///
/// Verifies the pinned server `SHA-512` fingerprint before touching the network and encrypts the
/// player's `uid` on packet 1 using `DH(C_eph, S_static)`.
pub fn client_begin_handshake(
    pinned: &ClientPinnedIdentity,
    uid: &str,
    psk: &[u8; PSK_LEN],
    out: &mut [u8],
) -> Result<(ClientHandshakeState, usize), ProtoError> {
    verify_pinned_identity(pinned)?;
    let uid_bytes: &[u8] = validate_uid_bytes(uid.as_bytes())?.as_bytes();
    let total_len: usize = HELLO_INIT_AAD_LEN
        .checked_add(uid_bytes.len())
        .and_then(|n: usize| n.checked_add(AEAD_TAG_LEN))
        .ok_or(ProtoError::PacketTooLarge)?;
    if total_len > MAX_PACKET_SIZE {
        return Err(ProtoError::PacketTooLarge);
    }
    if out.len() < total_len {
        return Err(ProtoError::BufferTooSmall);
    }

    let mut raw_eph: Zeroizing<[u8; X25519_KEY_LEN]> = Zeroizing::new([0u8; X25519_KEY_LEN]);
    fill_os_random(raw_eph.as_mut());
    let eph_secret: StaticSecret = StaticSecret::from(*raw_eph);
    let eph_pub_bytes: [u8; X25519_KEY_LEN] = PublicKey::from(&eph_secret).to_bytes();
    let eph_secret_bytes: Zeroizing<[u8; X25519_KEY_LEN]> = Zeroizing::new(eph_secret.to_bytes());
    let client_nonce: [u8; HANDSHAKE_NONCE_LEN] = random_bytes_16();

    let dh1_shared: Zeroizing<[u8; X25519_KEY_LEN]> =
        x25519_dh_checked(&eph_secret_bytes, &pinned.public_key)?;
    let init_key: Zeroizing<[u8; AEAD_KEY_LEN]> = derive_hello_init_key(
        &dh1_shared,
        &client_nonce,
        &pinned.public_key,
        &eph_pub_bytes,
        psk,
    )?;

    write_common_header(out, PacketKind::HelloInit, 0)?;
    copy_into(out, OFFSET_HS_EPH_PUB, &eph_pub_bytes)?;
    copy_into(out, OFFSET_HS_NONCE, &client_nonce)?;

    let payload_end: usize = HELLO_INIT_AAD_LEN
        .checked_add(uid_bytes.len())
        .ok_or(ProtoError::BufferTooSmall)?;
    copy_into(out, HELLO_INIT_AAD_LEN, uid_bytes)?;

    let (aad_slice, body_and_tag): (&mut [u8], &mut [u8]) = out.split_at_mut(HELLO_INIT_AAD_LEN);
    let (cipher_slice, tag_rest): (&mut [u8], &mut [u8]) =
        body_and_tag.split_at_mut(uid_bytes.len());
    let nonce_bytes: [u8; AEAD_NONCE_LEN] = build_aead_nonce(PacketDirection::HelloInit, 0, 0);
    let cipher: ChaCha20Poly1305 = ChaCha20Poly1305::new((&*init_key).into());
    let tag: Tag = cipher
        .encrypt_inout_detached(&Nonce::from(nonce_bytes), aad_slice, cipher_slice.into())
        .map_err(|_err: chacha20poly1305::aead::Error| ProtoError::AuthenticationFailed)?;
    copy_into(tag_rest, 0, tag.as_slice())?;
    debug_assert_eq!(payload_end + AEAD_TAG_LEN, total_len);

    let state: ClientHandshakeState = ClientHandshakeState {
        client_eph_secret: *eph_secret_bytes,
        client_eph_pub: eph_pub_bytes,
        client_nonce,
        server_static_pub: pinned.public_key,
        dh1_shared: *dh1_shared,
    };
    Ok((state, total_len))
}

/// Server Step 1: authenticates and decrypts an incoming `HelloInit` datagram using `S_static`.
///
/// Rejects malformed headers, legacy `v2` packets, low-order keys, tampered `AAD`/ciphertext,
/// and invalid UIDs BEFORE allocating peer slots or generating server ephemeral keys.
pub fn server_decrypt_hello_init(
    server_identity: &ServerStaticIdentity,
    psk: &[u8; PSK_LEN],
    hello_init_buf: &[u8],
) -> Result<ParsedHelloInit, ProtoError> {
    let outer: Dhv3OuterHeader = decode_outer_header(hello_init_buf)?;
    if outer.kind != PacketKind::HelloInit {
        return Err(ProtoError::UnknownPacketKind(outer.kind.as_u8()));
    }
    let min_len: usize = HELLO_INIT_AAD_LEN + 1 + AEAD_TAG_LEN;
    if hello_init_buf.len() < min_len {
        return Err(ProtoError::Truncated);
    }

    let eph_end: usize = OFFSET_HS_EPH_PUB + X25519_KEY_LEN;
    let nonce_end: usize = OFFSET_HS_NONCE + HANDSHAKE_NONCE_LEN;
    let client_eph_pub: [u8; X25519_KEY_LEN] = hello_init_buf
        .get(OFFSET_HS_EPH_PUB..eph_end)
        .and_then(|s: &[u8]| s.try_into().ok())
        .ok_or(ProtoError::Truncated)?;
    let client_nonce: [u8; HANDSHAKE_NONCE_LEN] = hello_init_buf
        .get(OFFSET_HS_NONCE..nonce_end)
        .and_then(|s: &[u8]| s.try_into().ok())
        .ok_or(ProtoError::Truncated)?;

    let aad: &[u8] = hello_init_buf
        .get(..HELLO_INIT_AAD_LEN)
        .ok_or(ProtoError::Truncated)?;
    let body_and_tag: &[u8] = hello_init_buf
        .get(HELLO_INIT_AAD_LEN..)
        .ok_or(ProtoError::Truncated)?;
    let ct_len: usize = body_and_tag
        .len()
        .checked_sub(AEAD_TAG_LEN)
        .ok_or(ProtoError::Truncated)?;
    if ct_len == 0 || ct_len > MAX_UID_LEN {
        return Err(ProtoError::InvalidUid);
    }

    let dh1_shared: Zeroizing<[u8; X25519_KEY_LEN]> =
        x25519_dh_checked(&server_identity.secret_bytes, &client_eph_pub)?;
    let init_key: Zeroizing<[u8; AEAD_KEY_LEN]> = derive_hello_init_key(
        &dh1_shared,
        &client_nonce,
        &server_identity.public_bytes,
        &client_eph_pub,
        psk,
    )?;

    let mut plain_buf: [u8; MAX_UID_LEN] = [0u8; MAX_UID_LEN];
    let plain_slice: &mut [u8] = &mut plain_buf[..ct_len];
    plain_slice.copy_from_slice(&body_and_tag[..ct_len]);
    let tag_slice: &[u8] = &body_and_tag[ct_len..];
    let nonce_bytes: [u8; AEAD_NONCE_LEN] = build_aead_nonce(PacketDirection::HelloInit, 0, 0);
    let tag_arr: [u8; AEAD_TAG_LEN] = tag_slice
        .try_into()
        .map_err(|_err: core::array::TryFromSliceError| ProtoError::Truncated)?;
    let cipher: ChaCha20Poly1305 = ChaCha20Poly1305::new((&*init_key).into());
    cipher
        .decrypt_inout_detached(
            &Nonce::from(nonce_bytes),
            aad,
            plain_slice.into(),
            &Tag::from(tag_arr),
        )
        .map_err(|_err: chacha20poly1305::aead::Error| ProtoError::AuthenticationFailed)?;

    let uid_str: &str = validate_uid_bytes(plain_slice)?;
    Ok(ParsedHelloInit {
        uid: uid_str.to_owned(),
        client_eph_pub,
        client_nonce,
        server_static_pub: server_identity.public_bytes,
        dh1_shared: *dh1_shared,
    })
}

/// Server Step 2: generates a fresh ephemeral `X25519` keypair `S_eph` (immediately zeroized
/// after `DH2`), derives directional `(k_c2s, k_s2c)` via `HKDF-SHA256`, writes the 82-byte
/// authenticated `HelloAck` into `ack_out`, and returns `(SessionTx, SessionRx, wire_len)`.
pub fn server_finish_handshake(
    parsed: &ParsedHelloInit,
    match_salt: &[u8; MATCH_SALT_LEN],
    psk: &[u8; PSK_LEN],
    assigned_peer_slot: u16,
    session_id: u32,
    ack_out: &mut [u8],
) -> Result<(SessionTx, SessionRx, usize), ProtoError> {
    let valid_slot: u16 = validate_peer_slot(assigned_peer_slot)?;
    if session_id == 0 {
        return Err(ProtoError::SessionIdMismatch);
    }
    if ack_out.len() < HELLO_ACK_TOTAL_LEN {
        return Err(ProtoError::BufferTooSmall);
    }

    let mut raw_srv_eph: Zeroizing<[u8; X25519_KEY_LEN]> = Zeroizing::new([0u8; X25519_KEY_LEN]);
    fill_os_random(raw_srv_eph.as_mut());
    let srv_eph_secret: StaticSecret = StaticSecret::from(*raw_srv_eph);
    let srv_eph_pub: [u8; X25519_KEY_LEN] = PublicKey::from(&srv_eph_secret).to_bytes();
    let srv_eph_bytes: Zeroizing<[u8; X25519_KEY_LEN]> = Zeroizing::new(srv_eph_secret.to_bytes());
    let dh2_shared: Zeroizing<[u8; X25519_KEY_LEN]> =
        x25519_dh_checked(&srv_eph_bytes, &parsed.client_eph_pub)?;
    // Drop ephemeral private key immediately after computing DH2.
    drop(srv_eph_bytes);
    drop(srv_eph_secret);
    drop(raw_srv_eph);

    let server_nonce: [u8; HANDSHAKE_NONCE_LEN] = derive_server_nonce(match_salt);
    let keys: DerivedSessionKeys = derive_session_keys(&HandshakeKeyInputs {
        dh1_shared: &parsed.dh1_shared,
        dh2_shared: &dh2_shared,
        server_static_pub: &parsed.server_static_pub,
        client_eph_pub: &parsed.client_eph_pub,
        client_nonce: &parsed.client_nonce,
        server_eph_pub: &srv_eph_pub,
        server_nonce: &server_nonce,
        session_id,
        psk,
    })?;

    write_common_header(ack_out, PacketKind::HelloAck, 0)?;
    copy_into(ack_out, OFFSET_HS_EPH_PUB, &srv_eph_pub)?;
    copy_into(ack_out, OFFSET_HS_NONCE, &server_nonce)?;
    copy_into(
        ack_out,
        OFFSET_HELLO_ACK_SESSION_ID,
        &session_id.to_le_bytes(),
    )?;
    copy_into(ack_out, HELLO_ACK_AAD_LEN, &valid_slot.to_le_bytes())?;

    let (aad_slice, body_and_tag): (&mut [u8], &mut [u8]) = ack_out.split_at_mut(HELLO_ACK_AAD_LEN);
    let (cipher_slice, tag_rest): (&mut [u8], &mut [u8]) =
        body_and_tag.split_at_mut(HELLO_ACK_PLAINTEXT_LEN);
    let ack_nonce: [u8; AEAD_NONCE_LEN] = build_aead_nonce(
        PacketDirection::ServerToClient,
        session_id,
        COUNTER_HELLO_ACK,
    );
    let s2c_cipher: ChaCha20Poly1305 = ChaCha20Poly1305::new((&keys.server_to_client_key).into());
    let tag: Tag = s2c_cipher
        .encrypt_inout_detached(&Nonce::from(ack_nonce), aad_slice, cipher_slice.into())
        .map_err(|_err: chacha20poly1305::aead::Error| ProtoError::AuthenticationFailed)?;
    copy_into(tag_rest, 0, tag.as_slice())?;

    let tx: SessionTx = SessionTx::new(
        session_id,
        valid_slot,
        PacketDirection::ServerToClient,
        keys.server_to_client_key,
    );
    let rx: SessionRx = SessionRx::new(
        session_id,
        PacketDirection::ClientToServer,
        keys.client_to_server_key,
    );
    Ok((tx, rx, HELLO_ACK_TOTAL_LEN))
}

/// Client Step 2: verifies an incoming `HelloAck` against `state` without consuming `state` on
/// error (preventing bogus injected packets from aborting a legitimate handshake), deriving
/// `(SessionTx, SessionRx)` on success.
///
/// Caller MUST drop `state` immediately after `Ok(...)` so `client_eph_secret` is zeroized.
pub fn client_verify_hello_ack(
    state: &ClientHandshakeState,
    psk: &[u8; PSK_LEN],
    hello_ack_buf: &[u8],
) -> Result<(SessionTx, SessionRx), ProtoError> {
    let outer: Dhv3OuterHeader = decode_outer_header(hello_ack_buf)?;
    if outer.kind != PacketKind::HelloAck {
        return Err(ProtoError::UnknownPacketKind(outer.kind.as_u8()));
    }
    if hello_ack_buf.len() != HELLO_ACK_TOTAL_LEN {
        return Err(ProtoError::MalformedPayload);
    }

    let eph_end: usize = OFFSET_HS_EPH_PUB + X25519_KEY_LEN;
    let nonce_end: usize = OFFSET_HS_NONCE + HANDSHAKE_NONCE_LEN;
    let server_eph_pub: [u8; X25519_KEY_LEN] = hello_ack_buf
        .get(OFFSET_HS_EPH_PUB..eph_end)
        .and_then(|s: &[u8]| s.try_into().ok())
        .ok_or(ProtoError::Truncated)?;
    let server_nonce: [u8; HANDSHAKE_NONCE_LEN] = hello_ack_buf
        .get(OFFSET_HS_NONCE..nonce_end)
        .and_then(|s: &[u8]| s.try_into().ok())
        .ok_or(ProtoError::Truncated)?;
    let session_id: u32 = read_u32_le(hello_ack_buf, OFFSET_HELLO_ACK_SESSION_ID)?;
    if session_id == 0 {
        return Err(ProtoError::SessionIdMismatch);
    }

    let dh2_shared: Zeroizing<[u8; X25519_KEY_LEN]> =
        x25519_dh_checked(&state.client_eph_secret, &server_eph_pub)?;
    let keys: DerivedSessionKeys = derive_session_keys(&HandshakeKeyInputs {
        dh1_shared: &state.dh1_shared,
        dh2_shared: &dh2_shared,
        server_static_pub: &state.server_static_pub,
        client_eph_pub: &state.client_eph_pub,
        client_nonce: &state.client_nonce,
        server_eph_pub: &server_eph_pub,
        server_nonce: &server_nonce,
        session_id,
        psk,
    })?;

    let aad: &[u8] = hello_ack_buf
        .get(..HELLO_ACK_AAD_LEN)
        .ok_or(ProtoError::Truncated)?;
    let ct_end: usize = HELLO_ACK_AAD_LEN + HELLO_ACK_PLAINTEXT_LEN;
    let mut plain_slot: [u8; HELLO_ACK_PLAINTEXT_LEN] = [0u8; HELLO_ACK_PLAINTEXT_LEN];
    plain_slot.copy_from_slice(
        hello_ack_buf
            .get(HELLO_ACK_AAD_LEN..ct_end)
            .ok_or(ProtoError::Truncated)?,
    );
    let tag_slice: &[u8] = hello_ack_buf.get(ct_end..).ok_or(ProtoError::Truncated)?;

    let ack_nonce: [u8; AEAD_NONCE_LEN] = build_aead_nonce(
        PacketDirection::ServerToClient,
        session_id,
        COUNTER_HELLO_ACK,
    );
    let tag_arr: [u8; AEAD_TAG_LEN] = tag_slice
        .try_into()
        .map_err(|_err: core::array::TryFromSliceError| ProtoError::Truncated)?;
    let s2c_cipher: ChaCha20Poly1305 = ChaCha20Poly1305::new((&keys.server_to_client_key).into());
    s2c_cipher
        .decrypt_inout_detached(
            &Nonce::from(ack_nonce),
            aad,
            (&mut plain_slot[..]).into(),
            &Tag::from(tag_arr),
        )
        .map_err(|_err: chacha20poly1305::aead::Error| ProtoError::AuthenticationFailed)?;

    let raw_slot: u16 = read_u16_le(&plain_slot, 0)?;
    let assigned_slot: u16 = validate_peer_slot(raw_slot)?;

    let tx: SessionTx = SessionTx::new(
        session_id,
        assigned_slot,
        PacketDirection::ClientToServer,
        keys.client_to_server_key,
    );
    let rx: SessionRx = SessionRx::new(
        session_id,
        PacketDirection::ServerToClient,
        keys.server_to_client_key,
    );
    Ok((tx, rx))
}

impl SessionTx {
    /// Constructs a new outbound AEAD encryptor initialized at counter `1`.
    pub(crate) fn new(
        session_id: u32,
        peer_slot: u16,
        direction: PacketDirection,
        key: [u8; AEAD_KEY_LEN],
    ) -> Self {
        let cipher: ChaCha20Poly1305 = ChaCha20Poly1305::new((&key).into());
        Self {
            session_id,
            peer_slot,
            direction,
            cipher,
            next_counter: AtomicU64::new(COUNTER_FIRST_DATA),
            _key_guard: Zeroizing::new(key),
        }
    }

    /// Returns the session's non-zero 32-bit identifier.
    #[must_use]
    pub const fn session_id(&self) -> u32 {
        self.session_id
    }

    /// Returns the peer slot (`1..=64`) bound to this session.
    #[must_use]
    pub const fn peer_slot(&self) -> u16 {
        self.peer_slot
    }

    /// Reserves the next strictly monotonic 64-bit packet counter lock-free without ever wrapping
    /// past [`COUNTER_REKEY_LIMIT`].
    fn alloc_counter(&self) -> Result<u64, ProtoError> {
        self.next_counter
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |curr: u64| {
                if (COUNTER_FIRST_DATA..COUNTER_REKEY_LIMIT).contains(&curr) {
                    Some(curr + 1)
                } else {
                    None
                }
            })
            .map_err(|_curr: u64| ProtoError::CounterExhausted)
    }

    /// Seals an already-written inner plaintext at `out[DATA_HEADER_LEN..DATA_HEADER_LEN + plain_len]`
    /// with a fresh counter, `AAD`, and 16-byte `Poly1305` tag.
    fn seal_in_place(&self, out: &mut [u8], plain_len: usize) -> Result<usize, ProtoError> {
        if plain_len == 0 || plain_len > MAX_DATA_PLAINTEXT_SIZE {
            return Err(ProtoError::PacketTooLarge);
        }
        let total_len: usize = DATA_OVERHEAD_LEN
            .checked_add(plain_len)
            .ok_or(ProtoError::PacketTooLarge)?;
        if total_len > MAX_PACKET_SIZE {
            return Err(ProtoError::PacketTooLarge);
        }
        if out.len() < total_len {
            return Err(ProtoError::BufferTooSmall);
        }

        let counter: u64 = self.alloc_counter()?;
        write_common_header(out, PacketKind::Data, 0)?;
        copy_into(out, OFFSET_DATA_SESSION_ID, &self.session_id.to_le_bytes())?;
        copy_into(out, OFFSET_DATA_COUNTER, &counter.to_le_bytes())?;

        let (aad_slice, body_and_tag): (&mut [u8], &mut [u8]) = out.split_at_mut(DATA_HEADER_LEN);
        let (cipher_slice, tag_rest): (&mut [u8], &mut [u8]) = body_and_tag.split_at_mut(plain_len);
        let nonce_bytes: [u8; AEAD_NONCE_LEN] =
            build_aead_nonce(self.direction, self.session_id, counter);
        let tag: Tag = self
            .cipher
            .encrypt_inout_detached(&Nonce::from(nonce_bytes), aad_slice, cipher_slice.into())
            .map_err(|_err: chacha20poly1305::aead::Error| ProtoError::AuthenticationFailed)?;
        copy_into(tag_rest, 0, tag.as_slice())?;
        Ok(total_len)
    }

    /// Zero-allocation lock-free encryption of an inner `VoiceFrame` directly into `out`.
    pub fn encrypt_voice_frame_into(
        &self,
        out: &mut [u8],
        peer_slot: u16,
        flags: u8,
        seq: u16,
        timestamp: u32,
        opus_payload: &[u8],
    ) -> Result<usize, ProtoError> {
        let plain_slice: &mut [u8] = out
            .get_mut(DATA_HEADER_LEN..)
            .ok_or(ProtoError::BufferTooSmall)?;
        let plain_len: usize = encode_inner_voice_frame_into(
            plain_slice,
            peer_slot,
            flags,
            seq,
            timestamp,
            opus_payload,
        )?;
        self.seal_in_place(out, plain_len)
    }

    /// Zero-allocation lock-free encryption of an inner `PeerMap` directly into `out`.
    pub fn encrypt_peer_map_into(
        &self,
        out: &mut [u8],
        entries: &[PeerMapEntry],
    ) -> Result<usize, ProtoError> {
        let plain_slice: &mut [u8] = out
            .get_mut(DATA_HEADER_LEN..)
            .ok_or(ProtoError::BufferTooSmall)?;
        let plain_len: usize = encode_inner_peer_map_into(plain_slice, entries)?;
        self.seal_in_place(out, plain_len)
    }

    /// Zero-allocation lock-free encryption of an inner `Bye` directly into `out`.
    pub fn encrypt_bye_into(&self, out: &mut [u8], peer_slot: u16) -> Result<usize, ProtoError> {
        let plain_slice: &mut [u8] = out
            .get_mut(DATA_HEADER_LEN..)
            .ok_or(ProtoError::BufferTooSmall)?;
        let plain_len: usize = encode_inner_bye_into(plain_slice, peer_slot)?;
        self.seal_in_place(out, plain_len)
    }

    /// Zero-allocation lock-free encryption of an inner `Keepalive` or `KeepaliveAck` into `out`.
    pub fn encrypt_keepalive_into(
        &self,
        out: &mut [u8],
        is_ack: bool,
    ) -> Result<usize, ProtoError> {
        let plain_slice: &mut [u8] = out
            .get_mut(DATA_HEADER_LEN..)
            .ok_or(ProtoError::BufferTooSmall)?;
        let plain_len: usize = encode_inner_keepalive_into(plain_slice, is_ack)?;
        self.seal_in_place(out, plain_len)
    }

    /// Zero-allocation lock-free encryption of any [`Dhv3Message`] directly into `out`.
    pub fn encrypt_message_into(
        &self,
        msg: &Dhv3Message,
        out: &mut [u8],
    ) -> Result<usize, ProtoError> {
        let plain_slice: &mut [u8] = out
            .get_mut(DATA_HEADER_LEN..)
            .ok_or(ProtoError::BufferTooSmall)?;
        let plain_len: usize = encode_inner_message_into(msg, plain_slice)?;
        self.seal_in_place(out, plain_len)
    }

    /// Encrypts any [`Dhv3Message`] into a newly allocated wire `Vec<u8>`.
    pub fn encrypt_message(&self, msg: &Dhv3Message) -> Result<Vec<u8>, ProtoError> {
        let mut scratch: [u8; MAX_PACKET_SIZE] = [0u8; MAX_PACKET_SIZE];
        let written: usize = self.encrypt_message_into(msg, &mut scratch)?;
        Ok(scratch[..written].to_vec())
    }
}

impl SessionRx {
    /// Constructs a new inbound AEAD decryptor with a clean 64-packet sliding replay window.
    pub(crate) fn new(
        session_id: u32,
        direction: PacketDirection,
        key: [u8; AEAD_KEY_LEN],
    ) -> Self {
        let cipher: ChaCha20Poly1305 = ChaCha20Poly1305::new((&key).into());
        Self {
            session_id,
            direction,
            cipher,
            replay: ReplayWindow::new(),
            _key_guard: Zeroizing::new(key),
        }
    }

    /// Returns the expected non-zero 32-bit `session_id`.
    #[must_use]
    pub const fn session_id(&self) -> u32 {
        self.session_id
    }

    /// Returns the highest authenticated packet counter accepted so far.
    #[must_use]
    pub const fn highest_counter(&self) -> u64 {
        self.replay.highest_counter()
    }

    /// Authenticates, replay-checks, and decrypts an incoming `DHV3` `Data` datagram.
    ///
    /// Security invariant: the 64-packet sliding replay window is advanced ONLY after
    /// `ChaCha20-Poly1305` verification passes, preventing forged high-counter `DoS` attacks.
    pub fn decrypt_packet(&mut self, packet: &[u8]) -> Result<Dhv3Message, ProtoError> {
        let header: Dhv3DataHeader = decode_data_header(packet)?;
        if header.session_id != self.session_id {
            return Err(ProtoError::SessionIdMismatch);
        }
        if !self.replay.is_acceptable(header.counter) {
            return Err(ProtoError::ReplayRejected);
        }

        let aad: &[u8] = packet.get(..DATA_HEADER_LEN).ok_or(ProtoError::Truncated)?;
        let body_and_tag: &[u8] = packet.get(DATA_HEADER_LEN..).ok_or(ProtoError::Truncated)?;
        let plain_len: usize = body_and_tag
            .len()
            .checked_sub(AEAD_TAG_LEN)
            .ok_or(ProtoError::Truncated)?;
        if plain_len == 0 || plain_len > MAX_DATA_PLAINTEXT_SIZE {
            return Err(ProtoError::MalformedPayload);
        }

        let mut plain_buf: [u8; MAX_DATA_PLAINTEXT_SIZE] = [0u8; MAX_DATA_PLAINTEXT_SIZE];
        let plain_slice: &mut [u8] = &mut plain_buf[..plain_len];
        plain_slice.copy_from_slice(&body_and_tag[..plain_len]);
        let tag_slice: &[u8] = &body_and_tag[plain_len..];

        let nonce_bytes: [u8; AEAD_NONCE_LEN] =
            build_aead_nonce(self.direction, header.session_id, header.counter);
        let tag_arr: [u8; AEAD_TAG_LEN] = tag_slice
            .try_into()
            .map_err(|_err: core::array::TryFromSliceError| ProtoError::Truncated)?;
        self.cipher
            .decrypt_inout_detached(
                &Nonce::from(nonce_bytes),
                aad,
                plain_slice.into(),
                &Tag::from(tag_arr),
            )
            .map_err(|_err: chacha20poly1305::aead::Error| ProtoError::AuthenticationFailed)?;

        // Advance replay window STRICTLY after Poly1305 tag verification succeeded.
        self.replay.accept(header.counter);
        decode_inner_message(plain_slice)
    }
}
