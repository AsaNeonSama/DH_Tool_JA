//! Build script configuring `X3DAudio1_7` exports, pinned `DHV3` server public key, and PE metadata.

use std::env;
use std::error::Error;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha512};

/// Pure raw hex filename for the pinned `X25519` server public key (`64` hex chars).
const FILE_CLIENT_PUBLIC_KEY: &str = "client_public.key";
/// Pure raw hex filename for the pinned `SHA-512` public key fingerprint (`128` hex chars).
const FILE_CLIENT_FINGERPRINT_SHA512: &str = "client_fingerprint.sha512";

/// Corresponding dev/test-only `X25519` public key used ONLY when `secrets/` files are absent
/// in non-release (`cargo test` / debug) builds. Never used in `--release` builds!
const DEV_ONLY_PUBLIC_HEX: &str =
    "132c442be010fbd57e72603328aa76e71fccc1503aae219327d14d9c9993f472";
/// Corresponding dev/test-only `SHA-512` fingerprint of [`DEV_ONLY_PUBLIC_HEX`].
const DEV_ONLY_SHA512_HEX: &str = "b9f2a6d2ebdf7230427570818cf9b9cdf473dd2fc1076cefae2b7094d9feead1bcf1bb5f2d965674faf8a79661309d7649413e9da5dc39fa1b4ce994c835fe20";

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

/// Converts one ASCII hex character into its 4-bit numeric value.
fn hex_nibble(ch: u8) -> Result<u8, Box<dyn Error>> {
    match ch {
        b'0'..=b'9' => Ok(ch - b'0'),
        b'a'..=b'f' => Ok(ch - b'a' + 10),
        b'A'..=b'F' => Ok(ch - b'A' + 10),
        _ => Err(format!("invalid hex byte: 0x{ch:02x}").into()),
    }
}

/// Formats a byte slice as a Rust `[u8; N]` literal.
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

/// Reads pure hex `client_public.key` and `client_fingerprint.sha512` (never opens any private
/// key file!) and cross-verifies `SHA-512(client_public.key) == client_fingerprint.sha512`.
fn load_and_verify_client_pinned_files(
    pub_path: &Path,
    fp_path: &Path,
) -> Result<([u8; 32], [u8; 64]), Box<dyn Error>> {
    let pub_raw: String = fs::read_to_string(pub_path)?;
    let fp_raw: String = fs::read_to_string(fp_path)?;
    let pub_bytes: [u8; 32] = decode_hex_exact::<32>(&pub_raw, FILE_CLIENT_PUBLIC_KEY)?;
    let expected_sha512: [u8; 64] =
        decode_hex_exact::<64>(&fp_raw, FILE_CLIENT_FINGERPRINT_SHA512)?;

    let mut hasher: Sha512 = Sha512::new();
    hasher.update(pub_bytes);
    let actual_sha512: [u8; 64] = hasher.finalize().into();
    if actual_sha512 != expected_sha512 {
        return Err(
            "client_fingerprint.sha512 does not match SHA-512(client_public.key) in secrets directory"
                .into(),
        );
    }

    Ok((pub_bytes, expected_sha512))
}

/// Resolves the relative `../../secrets` directory (or `DH_VOICE_SECRETS_DIR` override) and embeds
/// ONLY `client_public.key` + `client_fingerprint.sha512` into `OUT_DIR/voice_identity_client.rs`.
fn embed_client_pinned_identity(manifest_dir: &Path, out_dir: &Path) -> Result<(), Box<dyn Error>> {
    println!("cargo:rerun-if-env-changed=DH_VOICE_SECRETS_DIR");
    println!("cargo:rerun-if-env-changed=DH_VOICE_ALLOW_DEV_KEY");

    let env_dir: Option<PathBuf> = env::var("DH_VOICE_SECRETS_DIR")
        .ok()
        .map(|s: String| s.trim().to_owned())
        .filter(|s: &String| !s.is_empty())
        .map(PathBuf::from);
    let secrets_dir: PathBuf =
        env_dir.unwrap_or_else(|| manifest_dir.join("..").join("..").join("secrets"));
    let pub_path: PathBuf = secrets_dir.join(FILE_CLIENT_PUBLIC_KEY);
    let fp_path: PathBuf = secrets_dir.join(FILE_CLIENT_FINGERPRINT_SHA512);
    println!("cargo:rerun-if-changed={}", pub_path.display());
    println!("cargo:rerun-if-changed={}", fp_path.display());

    let profile: String = env::var("PROFILE").unwrap_or_default();
    let allow_dev_key: bool = env::var("DH_VOICE_ALLOW_DEV_KEY").as_deref() == Ok("1");

    let (pub_bytes, sha512_bytes, is_dev_fallback): ([u8; 32], [u8; 64], bool) = if pub_path
        .exists()
        && fp_path.exists()
    {
        let (pub_b, sha_b): ([u8; 32], [u8; 64]) =
            load_and_verify_client_pinned_files(&pub_path, &fp_path)?;
        (pub_b, sha_b, false)
    } else if pub_path.exists() || fp_path.exists() {
        return Err(format!(
            "Incomplete DHV3 client secrets in {}: both {FILE_CLIENT_PUBLIC_KEY} and \
                 {FILE_CLIENT_FINGERPRINT_SHA512} are required.",
            secrets_dir.display()
        )
        .into());
    } else if profile == "release" && !allow_dev_key {
        return Err(format!(
                "Missing DHV3 voice identity files ({FILE_CLIENT_PUBLIC_KEY}, \
                 {FILE_CLIENT_FINGERPRINT_SHA512}) in {}. Generate them with \
                 `cargo run -p dh-voice-proto --example gen_voice_identity` or set DH_VOICE_SECRETS_DIR.",
                secrets_dir.display()
            )
            .into());
    } else {
        let dev_pub: [u8; 32] = decode_hex_exact::<32>(DEV_ONLY_PUBLIC_HEX, "DEV_ONLY_PUBLIC")?;
        let dev_sha: [u8; 64] = decode_hex_exact::<64>(DEV_ONLY_SHA512_HEX, "DEV_ONLY_SHA512")?;
        let mut hasher: Sha512 = Sha512::new();
        hasher.update(dev_pub);
        let actual: [u8; 64] = hasher.finalize().into();
        if actual != dev_sha {
            return Err("internal DEV_ONLY_SHA512_HEX mismatch".into());
        }
        (dev_pub, dev_sha, true)
    };

    let generated: String = format!(
        "/// Pinned `X25519` static server public key (zero private key bytes in client binary).\n\
         pub const CLIENT_PINNED_SERVER_PUBLIC_KEY: [u8; 32] = {};\n\
         /// Pinned `SHA-512` fingerprint of [`CLIENT_PINNED_SERVER_PUBLIC_KEY`].\n\
         pub const CLIENT_PINNED_SERVER_PUBLIC_KEY_SHA512: [u8; 64] = {};\n\
         /// Whether this binary was compiled with the non-release dev/test fallback identity.\n\
         pub const CLIENT_IDENTITY_IS_DEV_FALLBACK: bool = {is_dev_fallback};\n",
        format_byte_array(&pub_bytes),
        format_byte_array(&sha512_bytes),
    );
    fs::write(out_dir.join("voice_identity_client.rs"), generated)?;
    Ok(())
}

/// Configures the `X3DAudio1_7` module definition export table, pinned `DHV3` server public key,
/// and Windows PE version metadata.
fn main() -> Result<(), Box<dyn Error>> {
    let manifest_dir_raw: String = env::var("CARGO_MANIFEST_DIR")?;
    let manifest_dir: PathBuf = PathBuf::from(manifest_dir_raw);
    let out_dir: PathBuf = PathBuf::from(env::var("OUT_DIR")?);
    let def_path: PathBuf = manifest_dir.join("x3daudio1_7.def");

    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={}", def_path.display());

    embed_client_pinned_identity(&manifest_dir, &out_dir)?;

    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let Some(def_str): Option<&str> = def_path.to_str() else {
            return Err("x3daudio1_7.def path must be valid UTF-8".into());
        };
        println!("cargo:rustc-cdylib-link-arg=/DEF:{def_str}");
        embed_windows_resources()?;
    }

    Ok(())
}

/// Compiles Windows PE version-info resources into the `dh_voice_client.dll` binary.
#[cfg(windows)]
fn embed_windows_resources() -> Result<(), Box<dyn Error>> {
    let mut res: winresource::WindowsResource = winresource::WindowsResource::new();
    res.set("ProductName", "DH_Tool_JA");
    res.set(
        "FileDescription",
        "Dread Hunger Client Encrypted DHV3 Dual-Mode UE4 Voice Bridge",
    );
    res.set("CompanyName", "アサネオン / Build With Antigravity");
    res.set("LegalCopyright", "アサネオン / Build With Antigravity");
    res.set("OriginalFilename", "dh_voice_client.dll");
    res.set("InternalName", "dh_voice_client");
    let pkg_version: &str = env!("CARGO_PKG_VERSION");
    let pe_version: String = format!("{pkg_version}.0");
    res.set("FileVersion", &pe_version);
    res.set("ProductVersion", &pe_version);
    res.compile()?;
    Ok(())
}

/// No-op resource embed stub for non-Windows builds.
#[cfg(not(windows))]
fn embed_windows_resources() -> Result<(), Box<dyn Error>> {
    Ok(())
}
