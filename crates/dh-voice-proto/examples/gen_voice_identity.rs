//! Offline permanent `DHV3` `X25519` voice identity generator.
//!
//! Writes 3 pure single-value hex files inside `secrets/` (or optional CLI directory argument):
//! - `server_private.key` (`64`-char hex `X25519` static private key; server-only)
//! - `client_public.key` (`64`-char hex `X25519` static public key)
//! - `client_fingerprint.sha512` (`128`-char hex `SHA-512` fingerprint of `client_public.key`)
//!
//! Never overwrites existing key files and never prints the private key to stdout/stderr.

use std::env;
use std::error::Error;
use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;

use dh_voice_proto::{
    compute_pubkey_sha512, ServerStaticIdentity, SHA512_DIGEST_LEN, X25519_KEY_LEN,
};
use zeroize::Zeroizing;

/// Formats a byte slice as lowercase hexadecimal.
fn to_hex_lower(bytes: &[u8]) -> String {
    let mut out: String = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _written: core::fmt::Result = write!(&mut out, "{byte:02x}");
    }
    out
}

/// Formats secret bytes as a trailing-newline lowercase hexadecimal string wrapped in [`Zeroizing`]
/// so no intermediate unzeroized heap copy of the private key hex is ever created.
fn secret_to_hex_line_zeroizing(bytes: &[u8]) -> Zeroizing<String> {
    let mut out: Zeroizing<String> = Zeroizing::new(String::with_capacity(bytes.len() * 2 + 1));
    for byte in bytes {
        let _written: core::fmt::Result = write!(&mut *out, "{byte:02x}");
    }
    out.push('\n');
    out
}

/// Generates the 3 pure identity files into `secrets/` (or argv\[1\]) without overwriting existing files.
fn main() -> Result<(), Box<dyn Error>> {
    let dir_arg: Option<String> = env::args().nth(1);
    let out_dir: PathBuf = dir_arg.map_or_else(|| PathBuf::from("secrets"), PathBuf::from);

    let priv_path: PathBuf = out_dir.join("server_private.key");
    let pub_path: PathBuf = out_dir.join("client_public.key");
    let fp_path: PathBuf = out_dir.join("client_fingerprint.sha512");

    for path in [&priv_path, &pub_path, &fp_path] {
        if path.exists() {
            return Err(format!(
                "Refusing to overwrite existing voice identity file: {}",
                path.display()
            )
            .into());
        }
    }

    if !out_dir.as_os_str().is_empty() && !out_dir.exists() {
        fs::create_dir_all(&out_dir)?;
    }

    let identity: ServerStaticIdentity = ServerStaticIdentity::generate();
    let priv_bytes: Zeroizing<[u8; X25519_KEY_LEN]> = identity.export_secret_bytes_zeroizing();
    let pub_bytes: &[u8; X25519_KEY_LEN] = identity.public_key();
    let pub_sha512: [u8; SHA512_DIGEST_LEN] = compute_pubkey_sha512(pub_bytes);

    let priv_content: Zeroizing<String> = secret_to_hex_line_zeroizing(priv_bytes.as_ref());
    let pub_hex: String = to_hex_lower(pub_bytes);
    let sha512_hex: String = to_hex_lower(&pub_sha512);

    fs::write(&priv_path, priv_content.as_bytes())?;
    fs::write(&pub_path, format!("{pub_hex}\n").as_bytes())?;
    fs::write(&fp_path, format!("{sha512_hex}\n").as_bytes())?;

    println!(
        "Generated 3 pure DHV3 voice identity files in: {}",
        out_dir.display()
    );
    println!("client_public.key={pub_hex}");
    println!("client_fingerprint.sha512={sha512_hex}");
    Ok(())
}
