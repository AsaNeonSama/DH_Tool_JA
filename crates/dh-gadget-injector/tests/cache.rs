use std::fs;

use dh_gadget_injector::GadgetCache;

#[test]
fn cache_extracts_hardlinks_and_cleans_up_in_japanese_path() {
    let base = std::env::temp_dir().join(format!("dh_cache_テスト日本語_{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);

    // Create a fake stale directory for an impossible dead PID
    let stale = base.join("run_99999999_1");
    fs::create_dir_all(&stale).unwrap();
    fs::write(stale.join("dummy.txt"), b"stale").unwrap();

    let cache = GadgetCache::open(Some(&base)).expect("open Japanese cache path");
    assert!(!stale.exists(), "stale run dir should be swept on open");
    assert!(cache.cached_dll_path().is_file());

    let round_dir_path;
    {
        let round = cache
            .prepare_round_dir(1, "console.log('hello');")
            .expect("prepare round dir");
        round_dir_path = round.dir().to_path_buf();
        assert!(round.gadget_dll_path().is_file());
        assert!(round.config_path().is_file());
        assert!(round.bundle_js_path().is_file());

        let cfg: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(round.config_path()).unwrap()).unwrap();
        assert_eq!(cfg["runtime"], "qjs");
        assert_eq!(cfg["interaction"]["type"], "script");
        assert_eq!(cfg["interaction"]["path"], "bundle.js");
        assert_eq!(cfg["interaction"]["on_load"], "resume");
    }
    assert!(
        !round_dir_path.exists(),
        "RoundTempDir must clean itself up on Drop"
    );

    let _ = fs::remove_dir_all(&base);
}

#[test]
fn cache_cleans_write_probe_recovers_corrupt_dll_and_avoids_round_collisions() {
    let base = std::env::temp_dir().join(format!("dh_cache_harden_{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();

    // Dead PID stale probe file must be swept alongside stale run_* directories.
    let stale_probe = base.join(".write_probe_99999999_1.tmp");
    fs::write(&stale_probe, b"").unwrap();

    let cache = GadgetCache::open(Some(&base)).expect("initial cache open");
    assert!(!stale_probe.exists(), "stale write probe must be swept");

    // Current process must NOT leave any `.write_probe_*.tmp` files behind on Windows.
    let leftover_probes: Vec<_> = fs::read_dir(&base)
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with(".write_probe_"))
        .collect();
    assert!(
        leftover_probes.is_empty(),
        "open() must close and delete its write probe file: {leftover_probes:?}"
    );

    // Corrupt the cached DLL on disk and verify GadgetCache::open recovers cleanly without leaking .tmp files.
    fs::write(cache.cached_dll_path(), b"CORRUPT_DLL_BYTES").unwrap();
    let recovered = GadgetCache::open(Some(&base)).expect("recover from corrupt cached DLL");
    assert!(recovered.cached_dll_path().metadata().unwrap().len() > 1024);
    let leftover_tmps: Vec<_> = fs::read_dir(&base)
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
        .collect();
    assert!(
        leftover_tmps.is_empty(),
        "corrupt cache recovery must not leak .tmp files: {leftover_tmps:?}"
    );

    // Simultaneous prepare_round_dir calls with the same round number must allocate distinct directories.
    let r1 = recovered
        .prepare_round_dir(7, "console.log(1);")
        .expect("round dir 1");
    let r2 = recovered
        .prepare_round_dir(7, "console.log(2);")
        .expect("round dir 2");
    assert_ne!(r1.dir(), r2.dir());
    let d1 = r1.dir().to_path_buf();
    let d2 = r2.dir().to_path_buf();
    drop(r1);
    drop(r2);
    assert!(!d1.exists());
    assert!(!d2.exists());

    let _ = fs::remove_dir_all(&base);
}
