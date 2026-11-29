use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use dh_client_launcher::builtin_dlls::{
    builtin_cache_candidates, builtin_dll_catalog, extract_builtin_dll_to,
    extract_enabled_builtin_dlls_in, selected_builtin_ids, short_sha256_prefix,
};
use dh_client_launcher::consts::builtin_dlls::{
    BUILTIN_CLIENT_CONSOLE_FILE_NAME, BUILTIN_EOS_FIX_FILE_NAME, BUILTIN_VOICE_CLIENT_FILE_NAME,
};
use dh_client_launcher::structs::builtin_dlls::{BuiltinDllConfig, BuiltinDllId};

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(1);

struct TempDirGuard {
    path: PathBuf,
}

impl TempDirGuard {
    fn new(prefix: &str) -> Self {
        let seq: u64 = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let dir: PathBuf = std::env::temp_dir().join(format!(
            "dh_client_launcher_builtin_{prefix}_{}_{}",
            std::process::id(),
            seq
        ));
        let _ = fs::remove_dir_all(&dir);
        assert!(
            fs::create_dir_all(&dir).is_ok(),
            "create temp cache dir: {}",
            dir.display()
        );
        Self { path: dir }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

#[test]
fn builtin_catalog_exposes_all_three_embedded_dlls_with_valid_digests() {
    let catalog = builtin_dll_catalog();
    assert_eq!(catalog.len(), 3);
    assert_eq!(catalog[0].id, "eos_fix");
    assert_eq!(catalog[0].label, "EOS修復 (公式再接続の不具合修正)");
    assert_eq!(
        catalog[0].description,
        "切断後の再接続回復・同ポート再起動修正"
    );
    assert_eq!(catalog[0].file_name, BUILTIN_EOS_FIX_FILE_NAME);
    assert_eq!(catalog[1].id, "client_console");
    assert_eq!(catalog[1].label, "UEデバッグコンソール (~/F10 で喚起)");
    assert_eq!(catalog[1].file_name, BUILTIN_CLIENT_CONSOLE_FILE_NAME);
    assert_eq!(catalog[2].id, "voice_chat");
    assert_eq!(catalog[2].file_name, BUILTIN_VOICE_CLIENT_FILE_NAME);

    for meta in &catalog {
        assert_eq!(meta.sha256.len(), 64);
        assert!(meta.raw_bytes > 4096);
    }
    assert_ne!(catalog[0].sha256, catalog[1].sha256);
    assert_ne!(catalog[1].sha256, catalog[2].sha256);
}

#[test]
fn extract_builtin_dlls_verifies_pe_header_hits_cache_and_recovers_from_tampering() {
    let tmp: TempDirGuard = TempDirGuard::new("extract");

    let eos_first =
        extract_builtin_dll_to(tmp.path(), BuiltinDllId::EosFix).expect("extract EOS Fix");
    assert!(!eos_first.cache_hit);
    assert!(eos_first.path.is_file());
    assert_eq!(
        eos_first.path.file_name().and_then(std::ffi::OsStr::to_str),
        Some(BUILTIN_EOS_FIX_FILE_NAME)
    );
    let raw_eos: Vec<u8> = fs::read(&eos_first.path).expect("read extracted EOS Fix");
    assert_eq!(&raw_eos[..2], b"MZ");

    let eos_cached =
        extract_builtin_dll_to(tmp.path(), BuiltinDllId::EosFix).expect("cache hit EOS Fix");
    assert!(eos_cached.cache_hit);
    assert_eq!(eos_cached.path, eos_first.path);

    // Console DLL extracts to a distinct isolated directory.
    let console = extract_builtin_dll_to(tmp.path(), BuiltinDllId::ClientConsole)
        .expect("extract Client Console");
    assert!(!console.cache_hit);
    assert_ne!(console.path, eos_first.path);
    assert_eq!(
        console.path.file_name().and_then(std::ffi::OsStr::to_str),
        Some(BUILTIN_CLIENT_CONSOLE_FILE_NAME)
    );

    // Tamper with cached file -> must detect SHA-256 mismatch and re-extract cleanly.
    fs::write(&eos_first.path, b"corrupted").expect("corrupt cached dll");
    let eos_repaired =
        extract_builtin_dll_to(tmp.path(), BuiltinDllId::EosFix).expect("repair EOS Fix");
    assert!(!eos_repaired.cache_hit);
    let repaired_bytes: Vec<u8> = fs::read(&eos_repaired.path).expect("read repaired dll");
    assert_eq!(repaired_bytes, raw_eos);
}

#[test]
fn extract_enabled_builtin_dlls_preserves_canonical_injection_order() {
    let tmp: TempDirGuard = TempDirGuard::new("order");

    let all_three: BuiltinDllConfig = BuiltinDllConfig {
        eos_fix: true,
        client_console: true,
        voice_chat: true,
    };
    let triple_result = extract_enabled_builtin_dlls_in(tmp.path(), &all_three)
        .expect("extract EOS Fix + Console + Voice");
    assert_eq!(triple_result.len(), 3);
    assert_eq!(triple_result[0].id, BuiltinDllId::EosFix);
    assert_eq!(triple_result[1].id, BuiltinDllId::ClientConsole);
    assert_eq!(triple_result[2].id, BuiltinDllId::VoiceClient);

    let default_pair: BuiltinDllConfig = BuiltinDllConfig::default();
    assert_eq!(
        selected_builtin_ids(&default_pair),
        vec![BuiltinDllId::EosFix, BuiltinDllId::ClientConsole]
    );
    let pair_result = extract_enabled_builtin_dlls_in(tmp.path(), &default_pair)
        .expect("extract default EOS Fix + Console");
    assert_eq!(pair_result.len(), 2);
    assert_eq!(pair_result[0].id, BuiltinDllId::EosFix);
    assert_eq!(pair_result[1].id, BuiltinDllId::ClientConsole);

    let disabled_cfg: BuiltinDllConfig = BuiltinDllConfig {
        eos_fix: false,
        client_console: false,
        voice_chat: false,
    };
    let empty_result =
        extract_enabled_builtin_dlls_in(tmp.path(), &disabled_cfg).expect("extract none");
    assert_eq!(empty_result.len(), 0);
}

#[test]
fn builtin_cache_candidates_include_fallback_under_base_dir() {
    let tmp: TempDirGuard = TempDirGuard::new("candidates");
    let candidates: Vec<PathBuf> = builtin_cache_candidates(tmp.path());
    assert!(candidates.len() >= 2);
    assert_eq!(
        candidates.last().map(PathBuf::as_path),
        Some(tmp.path().join(".dh_client_cache").as_path())
    );
}

#[test]
fn short_sha256_prefix_handles_ascii_short_empty_and_multibyte_utf8() {
    assert_eq!(short_sha256_prefix(""), "");
    assert_eq!(short_sha256_prefix("abcdef"), "abcdef");
    assert_eq!(
        short_sha256_prefix("0123456789abcdef0123456789abcdef"),
        "0123456789ab"
    );
    // Multi-byte Japanese UTF-8 must never panic or slice mid-codepoint.
    assert_eq!(
        short_sha256_prefix("あいうえおかきくけこさしすせそ"),
        "あいうえおかきくけこさし"
    );
}

#[test]
fn extract_enabled_builtin_dlls_in_leaves_no_write_probe_residue() {
    let tmp: TempDirGuard = TempDirGuard::new("probe_cleanup");
    let cfg: BuiltinDllConfig = BuiltinDllConfig {
        eos_fix: true,
        client_console: true,
        voice_chat: false,
    };
    let extracted = extract_enabled_builtin_dlls_in(tmp.path(), &cfg)
        .expect("extract EOS Fix + Console into temp dir");
    assert_eq!(extracted.len(), 2);

    let leftover_probes: Vec<String> = fs::read_dir(tmp.path())
        .expect("read cache root")
        .filter_map(Result::ok)
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| {
            name.starts_with(".write_probe_")
                || Path::new(name)
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("tmp"))
        })
        .collect();
    assert_eq!(leftover_probes, Vec::<String>::new());
}
