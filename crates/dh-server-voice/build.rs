//! Build script embedding the XOR-masked `DHV3` static `X25519` server identity and PE metadata.

use std::env;
use std::error::Error;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use sha2::{Digest, Sha256};
use x25519_dalek::{PublicKey, StaticSecret};

/// Pure raw hex filename for the server static `X25519` private key (`64` hex chars).
const FILE_SERVER_PRIVATE_KEY: &str = "server_private.key";
/// Pure raw hex filename for the corresponding `X25519` public key (`64` hex chars).
const FILE_CLIENT_PUBLIC_KEY: &str = "client_public.key";

/// Deterministic dev/test-only static `X25519` secret scalar used ONLY when `secrets/` files
/// are absent in non-release (`cargo test` / debug) builds. Never used in `--release` builds!
const DEV_ONLY_SECRET_HEX: &str =
    "4242424242424242424242424242424242424242424242424242424242424242";
/// Corresponding dev/test-only `X25519` public key for [`DEV_ONLY_SECRET_HEX`].
const DEV_ONLY_PUBLIC_HEX: &str =
    "132c442be010fbd57e72603328aa76e71fccc1503aae219327d14d9c9993f472";

/// Decodes a trimmed pure hexadecimal string of exact byte length `N`.
fn decode_hex_exact<const N: usize>(hex: &str, label: &str) -> Result<[u8; N], Box<dyn Error>> {
    let trimmed: &str = hex.trim();
    if trimmed.len() != N * 2 {
        return Err(format!(
            "{label}: invalid hex length (expected {} hex chars, got {})",
            N * 2,
            trimmed.len()
        )
        .into());
    }
    let mut out: [u8; N] = [0u8; N];
    let bytes: &[u8] = trimmed.as_bytes();
    for idx in 0..N {
        let hi: u8 = hex_nibble(bytes[idx * 2])?;
        let lo: u8 = hex_nibble(bytes[idx * 2 + 1])?;
        out[idx] = (hi << 4) | lo;
    }
    Ok(out)
}

/// Converts one ASCII hex character into its 4-bit value.
fn hex_nibble(ch: u8) -> Result<u8, Box<dyn Error>> {
    match ch {
        b'0'..=b'9' => Ok(ch - b'0'),
        b'a'..=b'f' => Ok(ch - b'a' + 10),
        b'A'..=b'F' => Ok(ch - b'A' + 10),
        _ => Err(format!("invalid hex byte: 0x{ch:02x}").into()),
    }
}

/// Formats a fixed byte array as a Rust `[u8; N]` literal.
fn format_byte_array(bytes: &[u8]) -> String {
    let mut out: String = String::with_capacity(bytes.len() * 6 + 2);
    out.push('[');
    for (idx, byte) in bytes.iter().enumerate() {
        if idx > 0 {
            out.push_str(", ");
        }
        let _written: core::fmt::Result = write!(&mut out, "0x{byte:02X}");
    }
    out.push(']');
    out
}

/// Reads pure hex `server_private.key` and `client_public.key` and cross-verifies
/// `X25519(server_private) == client_public` at compile time.
fn load_and_verify_server_keys(
    priv_path: &Path,
    pub_path: &Path,
) -> Result<([u8; 32], [u8; 32]), Box<dyn Error>> {
    let priv_raw: String = fs::read_to_string(priv_path)?;
    let pub_raw: String = fs::read_to_string(pub_path)?;
    let priv_bytes: [u8; 32] = decode_hex_exact::<32>(&priv_raw, FILE_SERVER_PRIVATE_KEY)?;
    let pub_bytes: [u8; 32] = decode_hex_exact::<32>(&pub_raw, FILE_CLIENT_PUBLIC_KEY)?;

    let derived_pub: [u8; 32] = PublicKey::from(&StaticSecret::from(priv_bytes)).to_bytes();
    if derived_pub != pub_bytes {
        return Err(
            "X25519(server_private.key) does not match client_public.key in secrets directory"
                .into(),
        );
    }
    Ok((priv_bytes, pub_bytes))
}

/// Generates an at-rest 32-byte XOR mask so the compiled binary does not store raw key bytes.
fn derive_build_xor_mask(pub_bytes: &[u8; 32]) -> [u8; 32] {
    let nanos: u128 = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |dur: std::time::Duration| dur.as_nanos());
    let pid: u32 = std::process::id();
    let mut hasher: Sha256 = Sha256::new();
    hasher.update(b"dhv3-server-at-rest-mask-v1");
    hasher.update(pub_bytes);
    hasher.update(nanos.to_le_bytes());
    hasher.update(pid.to_le_bytes());
    hasher.finalize().into()
}

/// Resolves the relative `../../secrets` directory (or `DH_VOICE_SECRETS_DIR` override) and writes
/// `OUT_DIR/voice_identity_server.rs`.
fn embed_server_voice_identity(manifest_dir: &Path, out_dir: &Path) -> Result<(), Box<dyn Error>> {
    println!("cargo:rerun-if-env-changed=DH_VOICE_SECRETS_DIR");
    println!("cargo:rerun-if-env-changed=DH_VOICE_ALLOW_DEV_KEY");

    let env_dir: Option<PathBuf> = env::var("DH_VOICE_SECRETS_DIR")
        .ok()
        .map(|s: String| s.trim().to_owned())
        .filter(|s: &String| !s.is_empty())
        .map(PathBuf::from);
    let secrets_dir: PathBuf =
        env_dir.unwrap_or_else(|| manifest_dir.join("..").join("..").join("secrets"));
    let priv_path: PathBuf = secrets_dir.join(FILE_SERVER_PRIVATE_KEY);
    let pub_path: PathBuf = secrets_dir.join(FILE_CLIENT_PUBLIC_KEY);
    println!("cargo:rerun-if-changed={}", priv_path.display());
    println!("cargo:rerun-if-changed={}", pub_path.display());

    let profile: String = env::var("PROFILE").unwrap_or_default();
    let allow_dev_key: bool = env::var("DH_VOICE_ALLOW_DEV_KEY").as_deref() == Ok("1");

    let (secret_bytes, pub_bytes, is_dev_fallback): ([u8; 32], [u8; 32], bool) = if priv_path
        .exists()
        && pub_path.exists()
    {
        let (priv_b, pub_b): ([u8; 32], [u8; 32]) =
            load_and_verify_server_keys(&priv_path, &pub_path)?;
        (priv_b, pub_b, false)
    } else if priv_path.exists() || pub_path.exists() {
        return Err(format!(
            "Incomplete DHV3 server secrets in {}: both {FILE_SERVER_PRIVATE_KEY} and \
                 {FILE_CLIENT_PUBLIC_KEY} are required.",
            secrets_dir.display()
        )
        .into());
    } else if profile == "release" && !allow_dev_key {
        return Err(format!(
                "Missing DHV3 voice identity files ({FILE_SERVER_PRIVATE_KEY}, {FILE_CLIENT_PUBLIC_KEY}) \
                 in {}. Generate them with `cargo run -p dh-voice-proto --example gen_voice_identity` \
                 or set DH_VOICE_SECRETS_DIR.",
                secrets_dir.display()
            )
            .into());
    } else {
        let dev_priv: [u8; 32] = decode_hex_exact::<32>(DEV_ONLY_SECRET_HEX, "DEV_ONLY_SECRET")?;
        let dev_pub: [u8; 32] = decode_hex_exact::<32>(DEV_ONLY_PUBLIC_HEX, "DEV_ONLY_PUBLIC")?;
        let derived: [u8; 32] = PublicKey::from(&StaticSecret::from(dev_priv)).to_bytes();
        if derived != dev_pub {
            return Err("internal DEV_ONLY_PUBLIC_HEX mismatch".into());
        }
        (dev_priv, dev_pub, true)
    };

    let mask: [u8; 32] = derive_build_xor_mask(&pub_bytes);
    let mut masked: [u8; 32] = [0u8; 32];
    for idx in 0..32 {
        masked[idx] = secret_bytes[idx] ^ mask[idx];
    }

    let generated: String = format!(
        "/// Build-time XOR-masked `X25519` static server private key.\n\
         pub const SERVER_STATIC_SECRET_MASKED: [u8; 32] = {};\n\
         /// Build-time 32-byte XOR unmasking pad.\n\
         pub const SERVER_STATIC_SECRET_MASK: [u8; 32] = {};\n\
         /// Embedded `X25519` static server public key.\n\
         pub const SERVER_STATIC_PUBLIC_KEY: [u8; 32] = {};\n\
         /// Whether this binary was compiled with the non-release dev/test fallback identity.\n\
         pub const SERVER_IDENTITY_IS_DEV_FALLBACK: bool = {is_dev_fallback};\n",
        format_byte_array(&masked),
        format_byte_array(&mask),
        format_byte_array(&pub_bytes),
    );
    fs::write(out_dir.join("voice_identity_server.rs"), generated)?;
    Ok(())
}

/// Embeds Windows PE version metadata and the XOR-masked `DHV3` static server identity into `dh_voice_server.dll`.
fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo:rerun-if-changed=build.rs");

    let manifest_dir: PathBuf = PathBuf::from(env::var("CARGO_MANIFEST_DIR")?);
    let out_dir: PathBuf = PathBuf::from(env::var("OUT_DIR")?);
    embed_server_voice_identity(&manifest_dir, &out_dir)?;

    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_windows_resources()?;
    }

    Ok(())
}

/// Compiles Windows PE version-info resources into the `dh_voice_server.dll` binary.
#[cfg(windows)]
fn embed_windows_resources() -> Result<(), Box<dyn Error>> {
    let mut res: winresource::WindowsResource = winresource::WindowsResource::new();
    res.set("ProductName", "DH_Tool_JA");
    res.set(
        "FileDescription",
        "Dread Hunger Dedicated Server Encrypted DHV3 Voice Relay",
    );
    res.set("CompanyName", "アサネオン / Build With Antigravity");
    res.set("LegalCopyright", "アサネオン / Build With Antigravity");
    res.set("OriginalFilename", "dh_voice_server.dll");
    res.set("InternalName", "dh_voice_server");
    let pkg_version: &str = env!("CARGO_PKG_VERSION");
    let pe_version: String = format!("{pkg_version}.0");
    res.set("FileVersion", &pe_version);
    res.set("ProductVersion", &pe_version);
    res.compile()?;
    Ok(())
}

/// No-op Windows resource embedder stub for non-Windows hosts.
#[cfg(not(windows))]
fn embed_windows_resources() -> Result<(), Box<dyn Error>> {
    Ok(())
}
