use std::env;
use std::error::Error;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256, Sha512};

/// Expected lowercase SHA-512 digest of the vanilla official `DreadHunger-WindowsNoEditor.sig`.
const EXPECTED_OFFICIAL_BASE_SIG_SHA512: &str = "5118022f304a23c1cb6d24d1be5703cdb32e9b843e9d997baf0ef722e71cb84b94004b380a65ef503797d732d9dc093575c05176f87f8b235b3fae8062665a3b";

/// Generic build-time table of PAK-linked silent companion DLLs staged under
/// `tools/assets/advanced_content/client/dll/<mod_id>/`.
const PAK_COMPANION_DLL_ASSETS: &[(&str, &[&str], &str)] = &[(
    "TOTEM_SPELLS",
    &[
        "advanced_content",
        "client",
        "dll",
        "totem_spells",
        "dh_client_totem_spells.dll",
    ],
    "pak_companion_totem_spells.dll.zst",
)];

/// Formats a `usize` integer with underscore thousands separators for generated Rust constants.
fn format_usize_literal(value: usize) -> String {
    let digits: String = value.to_string();
    let mut out: String = String::with_capacity(digits.len() + digits.len() / 3);
    for (idx, ch) in digits.chars().enumerate() {
        let remaining: usize = digits.len() - idx;
        if idx > 0 && remaining.is_multiple_of(3) {
            out.push('_');
        }
        out.push(ch);
    }
    out
}

/// Computes the lowercase 64-character hexadecimal SHA-256 digest of `bytes`.
fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher: Sha256 = Sha256::new();
    hasher.update(bytes);
    let digest: [u8; 32] = hasher.finalize().into();
    let mut out: String = String::with_capacity(64);
    for b in digest {
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

/// Computes the lowercase 128-character hexadecimal SHA-512 digest of `bytes`.
fn sha512_hex(bytes: &[u8]) -> String {
    let mut hasher: Sha512 = Sha512::new();
    hasher.update(bytes);
    let digest: [u8; 64] = hasher.finalize().into();
    let mut out: String = String::with_capacity(128);
    for b in digest {
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

/// Verifies the staged official `.sig` file against [`EXPECTED_OFFICIAL_BASE_SIG_SHA512`] and writes
/// the smaller of its zstd-compressed or raw representation into `out_dir`.
fn embed_official_base_sig(
    src_path: &Path,
    out_dir: &Path,
) -> Result<(usize, usize, bool), Box<dyn Error>> {
    println!("cargo:rerun-if-changed={}", src_path.display());

    let raw_bytes: Vec<u8> = fs::read(src_path).map_err(|err: std::io::Error| {
        format!(
            "Failed to read official base .sig asset at {}: {err}",
            src_path.display()
        )
    })?;
    let actual_sha512: String = sha512_hex(&raw_bytes);
    if !actual_sha512.eq_ignore_ascii_case(EXPECTED_OFFICIAL_BASE_SIG_SHA512) {
        return Err(format!(
            "Official base .sig SHA-512 mismatch at {}: expected {EXPECTED_OFFICIAL_BASE_SIG_SHA512}, got {actual_sha512}",
            src_path.display()
        )
        .into());
    }

    let raw_len: usize = raw_bytes.len();
    let compressed: Vec<u8> = zstd::stream::encode_all(&raw_bytes[..], 19)?;
    let out_path: PathBuf = out_dir.join("official_base.sig.bin");
    if compressed.len() < raw_len {
        fs::write(&out_path, &compressed)?;
        Ok((raw_len, compressed.len(), true))
    } else {
        fs::write(&out_path, &raw_bytes)?;
        Ok((raw_len, raw_len, false))
    }
}

/// Validates and zstd-compresses a staged PAK companion DLL into `out_dir`, returning `(sha512, raw_len)`.
fn compress_pak_companion_dll(
    src_path: &Path,
    out_dir: &Path,
    out_file_name: &str,
) -> Result<(String, usize), Box<dyn Error>> {
    println!("cargo:rerun-if-changed={}", src_path.display());

    let raw_bytes: Vec<u8> = fs::read(src_path).map_err(|err: std::io::Error| {
        format!(
            "Failed to read staged PAK companion DLL at {}: {err}. \
             Build the companion DLL crate (e.g. dh-client-totem-spells) first.",
            src_path.display()
        )
    })?;
    if raw_bytes.len() < 2 || raw_bytes[0] != b'M' || raw_bytes[1] != b'Z' {
        return Err(format!(
            "Staged PAK companion DLL {} is not a valid PE binary",
            src_path.display()
        )
        .into());
    }

    let sha512: String = sha512_hex(&raw_bytes);
    let raw_len: usize = raw_bytes.len();
    let compressed: Vec<u8> = zstd::stream::encode_all(&raw_bytes[..], 19)?;
    let out_path: PathBuf = out_dir.join(out_file_name);
    fs::write(&out_path, compressed)?;
    Ok((sha512, raw_len))
}

/// Validates and zstd-compresses a staged built-in client DLL into `out_dir`, returning `(sha256, raw_len)`.
fn compress_builtin_dll(
    src_path: &Path,
    out_dir: &Path,
    out_file_name: &str,
) -> Result<(String, usize), Box<dyn Error>> {
    println!("cargo:rerun-if-changed={}", src_path.display());

    let raw_bytes: Vec<u8> = fs::read(src_path).map_err(|err: std::io::Error| {
        format!(
            "Failed to read staged built-in client DLL at {}: {err}. \
             Build dh-client-eos-fix, dh-client-console, and dh-client-voice first.",
            src_path.display()
        )
    })?;
    if raw_bytes.len() < 2 || raw_bytes[0] != b'M' || raw_bytes[1] != b'Z' {
        return Err(format!(
            "Staged built-in client DLL {} is not a valid PE binary",
            src_path.display()
        )
        .into());
    }

    let sha256: String = sha256_hex(&raw_bytes);
    let raw_len: usize = raw_bytes.len();
    let compressed: Vec<u8> = zstd::stream::encode_all(&raw_bytes[..], 19)?;
    let out_path: PathBuf = out_dir.join(out_file_name);
    fs::write(&out_path, compressed)?;
    Ok((sha256, raw_len))
}

/// Validates a build-time `SemVer` string (`X.Y.Z` or `X.Y.Z-<prerelease>`).
fn is_valid_build_semver(version: &str) -> bool {
    if version.is_empty() || version.contains('+') {
        return false;
    }
    let (core, pre_opt): (&str, Option<&str>) = match version.split_once('-') {
        Some((c, p)) => (c, Some(p)),
        None => (version, None),
    };
    let mut parts: std::str::Split<'_, char> = core.split('.');
    let Some(maj): Option<&str> = parts.next() else {
        return false;
    };
    let Some(min): Option<&str> = parts.next() else {
        return false;
    };
    let Some(pat): Option<&str> = parts.next() else {
        return false;
    };
    if parts.next().is_some()
        || maj.is_empty()
        || min.is_empty()
        || pat.is_empty()
        || !maj.bytes().all(|b: u8| b.is_ascii_digit())
        || !min.bytes().all(|b: u8| b.is_ascii_digit())
        || !pat.bytes().all(|b: u8| b.is_ascii_digit())
    {
        return false;
    }
    if let Some(pre) = pre_opt {
        if pre.is_empty()
            || !pre.split('.').all(|seg: &str| {
                !seg.is_empty()
                    && seg
                        .bytes()
                        .all(|b: u8| b.is_ascii_alphanumeric() || b == b'-')
            })
        {
            return false;
        }
    }
    true
}

/// Resolves the embedded launcher version from optional `DH_BUILD_VERSION` (supporting pre-release
/// tags such as `v2.1.1-pre.<uuidv7>`) or falls back to `CARGO_PKG_VERSION`.
fn resolve_build_version() -> Result<String, Box<dyn Error>> {
    println!("cargo:rerun-if-env-changed=DH_BUILD_VERSION");
    let raw: String = match env::var("DH_BUILD_VERSION")
        .ok()
        .map(|val: String| val.trim().to_string())
        .filter(|val: &String| !val.is_empty())
    {
        Some(override_ver) => override_ver,
        None => env::var("CARGO_PKG_VERSION")?,
    };
    let normalized: String = raw
        .strip_prefix('v')
        .or_else(|| raw.strip_prefix('V'))
        .unwrap_or(&raw)
        .to_string();
    if !is_valid_build_semver(&normalized) {
        return Err(format!(
            "Invalid DH_BUILD_VERSION / CARGO_PKG_VERSION '{raw}': expected X.Y.Z or X.Y.Z-<prerelease>"
        )
        .into());
    }
    Ok(normalized)
}

/// Build script that embeds built-in DLLs, official `.sig`, PAK companion DLLs, and Tauri resources.
fn main() -> Result<(), Box<dyn Error>> {
    let build_version: String = resolve_build_version()?;
    println!("cargo:rustc-env=DH_APP_VERSION={build_version}");

    let manifest_dir_raw: String = env::var("CARGO_MANIFEST_DIR")?;
    let manifest_dir: PathBuf = PathBuf::from(manifest_dir_raw);
    let out_dir_raw: String = env::var("OUT_DIR")?;
    let out_dir: PathBuf = PathBuf::from(out_dir_raw);

    let icon_path: PathBuf = manifest_dir.join("icons").join("icon.ico");
    let assets_dir: PathBuf = manifest_dir.join("..").join("..").join("assets");

    let eos_fix_src: PathBuf = assets_dir
        .join("client_fix")
        .join("eos_fix")
        .join("eos_fix.dll");
    let client_console_src: PathBuf = assets_dir
        .join("client_fix")
        .join("client_console")
        .join("client_console.dll");
    let voice_src: PathBuf = assets_dir
        .join("voice_chat")
        .join("client")
        .join("dh_voice_client.dll");
    let official_sig_src: PathBuf = assets_dir
        .join("client_fix")
        .join("pak_sig")
        .join("official_base.sig");

    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=tauri.conf.json");
    println!("cargo:rerun-if-changed=pak_manifest.json");
    println!("cargo:rerun-if-changed={}", icon_path.display());

    let (eos_sha, eos_len): (String, usize) =
        compress_builtin_dll(&eos_fix_src, &out_dir, "eos_fix.dll.zst")?;
    let (console_sha, console_len): (String, usize) =
        compress_builtin_dll(&client_console_src, &out_dir, "client_console.dll.zst")?;
    let (voice_sha, voice_len): (String, usize) =
        compress_builtin_dll(&voice_src, &out_dir, "dh_voice_client.dll.zst")?;
    let (sig_raw_len, sig_embedded_len, sig_is_compressed): (usize, usize, bool) =
        embed_official_base_sig(&official_sig_src, &out_dir)?;

    let eos_len_lit: String = format_usize_literal(eos_len);
    let console_len_lit: String = format_usize_literal(console_len);
    let voice_len_lit: String = format_usize_literal(voice_len);
    let sig_raw_len_lit: String = format_usize_literal(sig_raw_len);
    let sig_embedded_len_lit: String = format_usize_literal(sig_embedded_len);

    let meta_rs: String = format!(
        "pub const EOS_FIX_SHA256: &str = \"{eos_sha}\";\n\
         pub const EOS_FIX_RAW_LEN: usize = {eos_len_lit};\n\
         pub const CLIENT_CONSOLE_SHA256: &str = \"{console_sha}\";\n\
         pub const CLIENT_CONSOLE_RAW_LEN: usize = {console_len_lit};\n\
         pub const VOICE_CLIENT_SHA256: &str = \"{voice_sha}\";\n\
         pub const VOICE_CLIENT_RAW_LEN: usize = {voice_len_lit};\n"
    );
    fs::write(out_dir.join("builtin_dlls_meta.rs"), meta_rs)?;

    let sig_meta_rs: String = format!(
        "/// Exact uncompressed byte size of the embedded official UE4 `.sig` payload.\n\
         pub const OFFICIAL_SIG_RAW_LEN: usize = {sig_raw_len_lit};\n\
         /// Embedded byte size stored in the launcher binary.\n\
         pub const OFFICIAL_SIG_EMBEDDED_LEN: usize = {sig_embedded_len_lit};\n\
         /// Whether [`EMBEDDED_OFFICIAL_BASE_SIG_BYTES`] is zstd-compressed.\n\
         pub const OFFICIAL_SIG_IS_COMPRESSED: bool = {sig_is_compressed};\n"
    );
    fs::write(out_dir.join("pak_sig_meta.rs"), sig_meta_rs)?;

    let mut companions_meta_rs: String = String::new();
    for (const_prefix, rel_segments, out_zst_name) in PAK_COMPANION_DLL_ASSETS {
        let mut src_path: PathBuf = assets_dir.clone();
        for seg in *rel_segments {
            src_path.push(seg);
        }
        let (comp_sha512, comp_len): (String, usize) =
            compress_pak_companion_dll(&src_path, &out_dir, out_zst_name)?;
        let comp_len_lit: String = format_usize_literal(comp_len);
        let _ = writeln!(
            &mut companions_meta_rs,
            "pub const PAK_COMPANION_{const_prefix}_SHA512: &str = \"{comp_sha512}\";\n\
             pub const PAK_COMPANION_{const_prefix}_RAW_LEN: usize = {comp_len_lit};"
        );
    }
    fs::write(out_dir.join("pak_companions_meta.rs"), companions_meta_rs)?;

    let win_attrs: tauri_build::WindowsAttributes =
        tauri_build::WindowsAttributes::new().window_icon_path(&icon_path);
    let attrs: tauri_build::Attributes =
        tauri_build::Attributes::new().windows_attributes(win_attrs);
    tauri_build::try_build(attrs)?;
    Ok(())
}
