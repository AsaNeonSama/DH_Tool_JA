//! Framing inspection and inner plaintext serialization for `DHV3` packets.

use crate::consts::{
    BYE_INNER_LEN, DATA_HEADER_LEN, DHV2_MAGIC, DHV3_COMMON_HEADER_LEN, DHV3_VERSION,
    INNER_MSG_BYE, INNER_MSG_KEEPALIVE, INNER_MSG_KEEPALIVE_ACK, INNER_MSG_PEER_MAP,
    INNER_MSG_VOICE_FRAME, KEEPALIVE_INNER_LEN, MAX_DATA_PLAINTEXT_SIZE, MAX_OPUS_PAYLOAD,
    MAX_PACKET_SIZE, MAX_PEERS, MAX_PEER_SLOT, MAX_UID_LEN, MIN_PEER_SLOT, OFFSET_DATA_COUNTER,
    OFFSET_DATA_SESSION_ID, OFFSET_MAGIC, OFFSET_OUTER_FLAGS, OFFSET_PKT_KIND, OFFSET_VERSION,
    PEER_MAP_ENTRY_OVERHEAD, VOICE_INNER_HEADER_LEN,
};
use crate::structs::{
    Dhv3DataHeader, Dhv3Message, Dhv3OuterHeader, InnerMsgType, PacketKind, PeerMapEntry,
    ProtoError,
};

/// Fast `O(1)` prefix check returning `true` for any datagram starting with `DHV2_MAGIC`.
///
/// The `FSocketBSD::RecvFrom` hook uses this to intercept every Dread Hunger voice datagram
/// (including legacy `v2`, malformed, or future-version frames) so none ever reach UE4's
/// `UNetConnection`.
#[must_use]
pub fn is_dhv2_packet(buf: &[u8]) -> bool {
    let magic_end: usize = OFFSET_MAGIC + DHV2_MAGIC.len();
    buf.get(OFFSET_MAGIC..magic_end) == Some(DHV2_MAGIC.as_slice())
}

/// Validates a player UID string (`1..=128` UTF-8 bytes, no embedded NUL).
pub(crate) fn validate_uid_bytes(bytes: &[u8]) -> Result<&str, ProtoError> {
    if bytes.is_empty() || bytes.len() > MAX_UID_LEN || bytes.contains(&0u8) {
        return Err(ProtoError::InvalidUid);
    }
    std::str::from_utf8(bytes).map_err(|_err: std::str::Utf8Error| ProtoError::InvalidUid)
}

/// Validates that a peer slot lies in the server-assigned range `1..=64`.
pub(crate) const fn validate_peer_slot(slot: u16) -> Result<u16, ProtoError> {
    if slot < MIN_PEER_SLOT || slot > MAX_PEER_SLOT {
        return Err(ProtoError::InvalidPeerSlot(slot));
    }
    Ok(slot)
}

/// Reads a single byte from `buf` at `offset` with bounds checking.
pub(crate) fn read_byte(buf: &[u8], offset: usize) -> Result<u8, ProtoError> {
    buf.get(offset).copied().ok_or(ProtoError::Truncated)
}

/// Reads a little-endian `u16` from `buf` at `offset` with checked bounds.
pub(crate) fn read_u16_le(buf: &[u8], offset: usize) -> Result<u16, ProtoError> {
    let end: usize = offset.checked_add(2).ok_or(ProtoError::Truncated)?;
    let slice: &[u8] = buf.get(offset..end).ok_or(ProtoError::Truncated)?;
    let bytes: [u8; 2] = slice
        .try_into()
        .map_err(|_err: core::array::TryFromSliceError| ProtoError::Truncated)?;
    Ok(u16::from_le_bytes(bytes))
}

/// Reads a little-endian `u32` from `buf` at `offset` with checked bounds.
pub(crate) fn read_u32_le(buf: &[u8], offset: usize) -> Result<u32, ProtoError> {
    let end: usize = offset.checked_add(4).ok_or(ProtoError::Truncated)?;
    let slice: &[u8] = buf.get(offset..end).ok_or(ProtoError::Truncated)?;
    let bytes: [u8; 4] = slice
        .try_into()
        .map_err(|_err: core::array::TryFromSliceError| ProtoError::Truncated)?;
    Ok(u32::from_le_bytes(bytes))
}

/// Reads a little-endian `u64` from `buf` at `offset` with checked bounds.
pub(crate) fn read_u64_le(buf: &[u8], offset: usize) -> Result<u64, ProtoError> {
    let end: usize = offset.checked_add(8).ok_or(ProtoError::Truncated)?;
    let slice: &[u8] = buf.get(offset..end).ok_or(ProtoError::Truncated)?;
    let bytes: [u8; 8] = slice
        .try_into()
        .map_err(|_err: core::array::TryFromSliceError| ProtoError::Truncated)?;
    Ok(u64::from_le_bytes(bytes))
}

/// Writes a single byte into `out` at `offset` with checked bounds.
pub(crate) fn write_byte(out: &mut [u8], offset: usize, value: u8) -> Result<(), ProtoError> {
    let slot: &mut u8 = out.get_mut(offset).ok_or(ProtoError::BufferTooSmall)?;
    *slot = value;
    Ok(())
}

/// Copies `src` into `out[offset..offset + src.len()]` with checked bounds.
pub(crate) fn copy_into(out: &mut [u8], offset: usize, src: &[u8]) -> Result<(), ProtoError> {
    let end: usize = offset
        .checked_add(src.len())
        .ok_or(ProtoError::BufferTooSmall)?;
    let dst: &mut [u8] = out.get_mut(offset..end).ok_or(ProtoError::BufferTooSmall)?;
    dst.copy_from_slice(src);
    Ok(())
}

/// Writes the 12-byte common `DHV3` outer header into `out[..12]`.
pub(crate) fn write_common_header(
    out: &mut [u8],
    kind: PacketKind,
    flags: u16,
) -> Result<(), ProtoError> {
    if out.len() < DHV3_COMMON_HEADER_LEN {
        return Err(ProtoError::BufferTooSmall);
    }
    copy_into(out, OFFSET_MAGIC, &DHV2_MAGIC)?;
    write_byte(out, OFFSET_VERSION, DHV3_VERSION)?;
    write_byte(out, OFFSET_PKT_KIND, kind.as_u8())?;
    copy_into(out, OFFSET_OUTER_FLAGS, &flags.to_le_bytes())?;
    Ok(())
}

/// Decodes and validates the common 12-byte `DHV3` outer framing header without allocating.
///
/// Hard fail-closed: rejects any packet whose version is not `DHV3_VERSION` (`3`), including
/// legacy unencrypted `v2` datagrams, and enforces `<= MAX_PACKET_SIZE` (`1200 B`).
pub fn decode_outer_header(buf: &[u8]) -> Result<Dhv3OuterHeader, ProtoError> {
    if buf.len() < DHV3_COMMON_HEADER_LEN {
        return Err(ProtoError::Truncated);
    }
    if buf.len() > MAX_PACKET_SIZE {
        return Err(ProtoError::PacketTooLarge);
    }
    if !is_dhv2_packet(buf) {
        return Err(ProtoError::InvalidMagic);
    }

    let version: u8 = read_byte(buf, OFFSET_VERSION)?;
    if version != DHV3_VERSION {
        return Err(ProtoError::UnsupportedVersion(version));
    }

    let raw_kind: u8 = read_byte(buf, OFFSET_PKT_KIND)?;
    let kind: PacketKind =
        PacketKind::from_u8(raw_kind).ok_or(ProtoError::UnknownPacketKind(raw_kind))?;
    let flags: u16 = read_u16_le(buf, OFFSET_OUTER_FLAGS)?;

    Ok(Dhv3OuterHeader {
        version,
        kind,
        flags,
    })
}

/// Decodes the 24-byte `Data` outer header (`session_id` + `counter`) without decrypting.
pub fn decode_data_header(buf: &[u8]) -> Result<Dhv3DataHeader, ProtoError> {
    let outer: Dhv3OuterHeader = decode_outer_header(buf)?;
    if outer.kind != PacketKind::Data {
        return Err(ProtoError::UnknownPacketKind(outer.kind.as_u8()));
    }
    if buf.len() < DATA_HEADER_LEN {
        return Err(ProtoError::Truncated);
    }
    let session_id: u32 = read_u32_le(buf, OFFSET_DATA_SESSION_ID)?;
    let counter: u64 = read_u64_le(buf, OFFSET_DATA_COUNTER)?;
    Ok(Dhv3DataHeader {
        flags: outer.flags,
        session_id,
        counter,
    })
}

/// Computes the exact inner plaintext byte length of a `PeerMap` message and validates all entries.
fn validate_peer_map_entries(entries: &[PeerMapEntry]) -> Result<usize, ProtoError> {
    if entries.len() > MAX_PEERS {
        return Err(ProtoError::TooManyPeers(entries.len()));
    }
    // 1 byte inner_type + 1 byte count
    let mut plaintext_len: usize = 2;
    for entry in entries {
        let _valid_slot: u16 = validate_peer_slot(entry.peer_slot)?;
        let _valid_uid: &str = validate_uid_bytes(entry.uid.as_bytes())?;
        let entry_size: usize = PEER_MAP_ENTRY_OVERHEAD
            .checked_add(entry.uid.len())
            .ok_or(ProtoError::PacketTooLarge)?;
        plaintext_len = plaintext_len
            .checked_add(entry_size)
            .ok_or(ProtoError::PacketTooLarge)?;
    }
    if plaintext_len > MAX_DATA_PLAINTEXT_SIZE {
        return Err(ProtoError::PacketTooLarge);
    }
    Ok(plaintext_len)
}

/// Serializes an inner `VoiceFrame` plaintext into `out` without heap allocation.
pub(crate) fn encode_inner_voice_frame_into(
    out: &mut [u8],
    peer_slot: u16,
    flags: u8,
    seq: u16,
    timestamp: u32,
    opus_payload: &[u8],
) -> Result<usize, ProtoError> {
    if opus_payload.len() > MAX_OPUS_PAYLOAD {
        return Err(ProtoError::OpusPayloadTooLarge(opus_payload.len()));
    }
    let total_len: usize = VOICE_INNER_HEADER_LEN
        .checked_add(opus_payload.len())
        .ok_or(ProtoError::PacketTooLarge)?;
    if total_len > MAX_DATA_PLAINTEXT_SIZE {
        return Err(ProtoError::PacketTooLarge);
    }
    if out.len() < total_len {
        return Err(ProtoError::BufferTooSmall);
    }

    write_byte(out, 0, INNER_MSG_VOICE_FRAME)?;
    write_byte(out, 1, flags)?;
    copy_into(out, 2, &peer_slot.to_le_bytes())?;
    copy_into(out, 4, &seq.to_le_bytes())?;
    copy_into(out, 6, &timestamp.to_le_bytes())?;
    copy_into(out, VOICE_INNER_HEADER_LEN, opus_payload)?;
    Ok(total_len)
}

/// Serializes an inner `PeerMap` plaintext into `out` without heap allocation.
pub(crate) fn encode_inner_peer_map_into(
    out: &mut [u8],
    entries: &[PeerMapEntry],
) -> Result<usize, ProtoError> {
    let total_len: usize = validate_peer_map_entries(entries)?;
    if out.len() < total_len {
        return Err(ProtoError::BufferTooSmall);
    }

    let count_u8: u8 = u8::try_from(entries.len())
        .map_err(|_err: core::num::TryFromIntError| ProtoError::TooManyPeers(entries.len()))?;
    write_byte(out, 0, INNER_MSG_PEER_MAP)?;
    write_byte(out, 1, count_u8)?;

    let mut cursor: usize = 2;
    for entry in entries {
        let uid_bytes: &[u8] = entry.uid.as_bytes();
        let uid_len_u8: u8 = u8::try_from(uid_bytes.len())
            .map_err(|_err: core::num::TryFromIntError| ProtoError::InvalidUid)?;
        copy_into(out, cursor, &entry.peer_slot.to_le_bytes())?;
        let len_offset: usize = cursor.checked_add(2).ok_or(ProtoError::BufferTooSmall)?;
        write_byte(out, len_offset, uid_len_u8)?;
        cursor = cursor
            .checked_add(PEER_MAP_ENTRY_OVERHEAD)
            .ok_or(ProtoError::BufferTooSmall)?;
        copy_into(out, cursor, uid_bytes)?;
        cursor = cursor
            .checked_add(uid_bytes.len())
            .ok_or(ProtoError::BufferTooSmall)?;
    }
    Ok(total_len)
}

/// Serializes an inner `Bye` plaintext into `out` without heap allocation.
pub(crate) fn encode_inner_bye_into(out: &mut [u8], peer_slot: u16) -> Result<usize, ProtoError> {
    if out.len() < BYE_INNER_LEN {
        return Err(ProtoError::BufferTooSmall);
    }
    write_byte(out, 0, INNER_MSG_BYE)?;
    copy_into(out, 1, &peer_slot.to_le_bytes())?;
    Ok(BYE_INNER_LEN)
}

/// Serializes an inner `Keepalive` or `KeepaliveAck` plaintext into `out` without heap allocation.
pub(crate) fn encode_inner_keepalive_into(
    out: &mut [u8],
    is_ack: bool,
) -> Result<usize, ProtoError> {
    if out.len() < KEEPALIVE_INNER_LEN {
        return Err(ProtoError::BufferTooSmall);
    }
    let tag: u8 = if is_ack {
        INNER_MSG_KEEPALIVE_ACK
    } else {
        INNER_MSG_KEEPALIVE
    };
    write_byte(out, 0, tag)?;
    Ok(KEEPALIVE_INNER_LEN)
}

/// Serializes any [`Dhv3Message`] inner plaintext into `out` without heap allocation.
pub(crate) fn encode_inner_message_into(
    msg: &Dhv3Message,
    out: &mut [u8],
) -> Result<usize, ProtoError> {
    match msg {
        Dhv3Message::PeerMap { entries } => encode_inner_peer_map_into(out, entries),
        Dhv3Message::VoiceFrame {
            peer_slot,
            flags,
            seq,
            timestamp,
            payload,
        } => encode_inner_voice_frame_into(out, *peer_slot, *flags, *seq, *timestamp, payload),
        Dhv3Message::Bye { peer_slot } => encode_inner_bye_into(out, *peer_slot),
        Dhv3Message::Keepalive => encode_inner_keepalive_into(out, false),
        Dhv3Message::KeepaliveAck => encode_inner_keepalive_into(out, true),
    }
}

/// Parses a decrypted inner plaintext slice into a strongly typed [`Dhv3Message`].
pub(crate) fn decode_inner_message(plaintext: &[u8]) -> Result<Dhv3Message, ProtoError> {
    let raw_type: u8 = read_byte(plaintext, 0)?;
    let msg_type: InnerMsgType =
        InnerMsgType::from_u8(raw_type).ok_or(ProtoError::UnknownInnerMsgType(raw_type))?;

    match msg_type {
        InnerMsgType::PeerMap => decode_inner_peer_map(plaintext),
        InnerMsgType::VoiceFrame => {
            if plaintext.len() < VOICE_INNER_HEADER_LEN {
                return Err(ProtoError::Truncated);
            }
            let flags: u8 = read_byte(plaintext, 1)?;
            let peer_slot: u16 = read_u16_le(plaintext, 2)?;
            let seq: u16 = read_u16_le(plaintext, 4)?;
            let timestamp: u32 = read_u32_le(plaintext, 6)?;
            let opus: &[u8] = plaintext
                .get(VOICE_INNER_HEADER_LEN..)
                .ok_or(ProtoError::Truncated)?;
            if opus.len() > MAX_OPUS_PAYLOAD {
                return Err(ProtoError::OpusPayloadTooLarge(opus.len()));
            }
            Ok(Dhv3Message::VoiceFrame {
                peer_slot,
                flags,
                seq,
                timestamp,
                payload: opus.to_vec(),
            })
        }
        InnerMsgType::Bye => {
            if plaintext.len() != BYE_INNER_LEN {
                return Err(ProtoError::MalformedPayload);
            }
            let peer_slot: u16 = read_u16_le(plaintext, 1)?;
            Ok(Dhv3Message::Bye { peer_slot })
        }
        InnerMsgType::Keepalive => {
            if plaintext.len() != KEEPALIVE_INNER_LEN {
                return Err(ProtoError::MalformedPayload);
            }
            Ok(Dhv3Message::Keepalive)
        }
        InnerMsgType::KeepaliveAck => {
            if plaintext.len() != KEEPALIVE_INNER_LEN {
                return Err(ProtoError::MalformedPayload);
            }
            Ok(Dhv3Message::KeepaliveAck)
        }
    }
}

/// Decodes a decrypted inner `PeerMap` plaintext buffer.
fn decode_inner_peer_map(plaintext: &[u8]) -> Result<Dhv3Message, ProtoError> {
    let count_byte: u8 = read_byte(plaintext, 1)?;
    let count: usize = usize::from(count_byte);
    if count > MAX_PEERS {
        return Err(ProtoError::TooManyPeers(count));
    }

    let mut entries: Vec<PeerMapEntry> = Vec::with_capacity(count);
    let mut cursor: usize = 2;

    for _idx in 0..count {
        let header_end: usize = cursor
            .checked_add(PEER_MAP_ENTRY_OVERHEAD)
            .ok_or(ProtoError::Truncated)?;
        if header_end > plaintext.len() {
            return Err(ProtoError::Truncated);
        }

        let raw_slot: u16 = read_u16_le(plaintext, cursor)?;
        let peer_slot: u16 = validate_peer_slot(raw_slot)?;
        let uid_len_offset: usize = cursor.checked_add(2).ok_or(ProtoError::Truncated)?;
        let uid_len: usize = usize::from(read_byte(plaintext, uid_len_offset)?);
        cursor = header_end;

        let uid_end: usize = cursor.checked_add(uid_len).ok_or(ProtoError::Truncated)?;
        let uid_slice: &[u8] = plaintext
            .get(cursor..uid_end)
            .ok_or(ProtoError::Truncated)?;
        let uid_str: &str = validate_uid_bytes(uid_slice)?;
        cursor = uid_end;

        entries.push(PeerMapEntry {
            peer_slot,
            uid: uid_str.to_owned(),
        });
    }

    if cursor != plaintext.len() {
        return Err(ProtoError::MalformedPayload);
    }

    Ok(Dhv3Message::PeerMap { entries })
}
