use std::ffi::OsString;
use std::fs;
use std::mem::size_of;
use std::path::{Path, PathBuf};

use dh_win32::consts::process::{
    DOS_HEADER_SIZE, DOS_LFANEW_OFFSET, DOS_MAGIC_MZ, IMAGE_FILE_MACHINE_AMD64,
    MAX_REASONABLE_LFANEW, MIN_OPTIONAL_HEADER64_SIZE, NT_ADDRESS_OF_ENTRY_POINT_OFFSET,
    NT_HEADER_READ_SIZE, NT_MACHINE_OFFSET, NT_OPTIONAL_MAGIC_OFFSET, NT_SIGNATURE_OFFSET,
    NT_SIZE_OF_HEADERS_OFFSET, NT_SIZE_OF_IMAGE_OFFSET, NT_SIZE_OF_OPTIONAL_HEADER_OFFSET,
    PE32_PLUS_OPTIONAL_MAGIC, PE_SIGNATURE,
};
use dh_win32::process::{
    build_command_line, build_unicode_environment_block, build_unicode_environment_block_filtered,
    find_processes_by_name, is_process_alive, is_process_alive_or_denied, list_processes,
    parse_dos_lfanew, parse_pe32_plus_entry_rva, read_remote_peb_and_oep,
    resolve_pe32_plus_oep_from_headers, shell_open_https_url, shell_open_uri, spawn_detached_gui,
    spawn_suspended, spawn_suspended_console, spawn_suspended_gui, validate_https_url,
    SpawnOptions,
};
use dh_win32::structs::process::ProcessBasicInformation;

#[test]
fn pbi_struct_is_48_bytes_on_x64() {
    assert_eq!(size_of::<ProcessBasicInformation>(), 48);
    assert_eq!(
        std::mem::offset_of!(ProcessBasicInformation, peb_base_address),
        8
    );
}

#[test]
fn command_line_quoting_handles_spaces_and_ue_args() {
    let exe = Path::new(r"C:\Program Files\Dread Hunger\Server.exe");
    let args = vec![
        "DreadHunger".to_string(),
        "Departure_Persistent?listen?Game=/Game/Test".to_string(),
        "-log".to_string(),
        "-port=7895".to_string(),
        "arg with spaces".to_string(),
    ];
    let cmd = build_command_line(exe, &args);
    assert_eq!(
        cmd,
        r#""C:\Program Files\Dread Hunger\Server.exe" DreadHunger Departure_Persistent?listen?Game=/Game/Test -log -port=7895 "arg with spaces""#
    );
}

#[test]
fn current_process_is_alive_and_enumerable() {
    let my_pid = std::process::id();
    assert!(is_process_alive(my_pid));
    assert!(!is_process_alive(0));

    let procs = list_processes();
    let me = procs
        .iter()
        .find(|p| p.pid == my_pid)
        .expect("current test exe in snapshot");
    let by_name = find_processes_by_name(&me.name.to_ascii_uppercase());
    assert!(by_name.iter().any(|p| p.pid == my_pid));
}

#[test]
fn spawn_suspended_reads_valid_peb_and_oep() {
    let cmd = Path::new(r"C:\Windows\System32\cmd.exe");
    let args = vec!["/C".to_string(), "exit 0".to_string()];
    let proc = spawn_suspended_console(cmd, &args, None).expect("spawn cmd.exe suspended");
    let pe = read_remote_peb_and_oep(proc.process_handle_raw()).expect("read PEB and OEP");

    assert_ne!(pe.peb_address, 0);
    assert_ne!(pe.image_base, 0);
    assert_ne!(pe.entry_point_rva, 0);
    assert_eq!(pe.oep, pe.image_base + u64::from(pe.entry_point_rva));

    proc.resume().expect("resume cmd.exe");
    let code = proc.wait_exit(5000).expect("wait cmd.exe");
    assert_eq!(code, Some(0));
}

#[test]
fn spawn_and_peb_reject_invalid_inputs() {
    assert!(spawn_suspended_console(Path::new(""), &[], None).is_err());
    assert!(spawn_suspended_console(Path::new("cmd\0.exe"), &[], None).is_err());
    assert!(spawn_suspended_console(
        Path::new(r"C:\Windows\System32\cmd.exe"),
        &["/C\0bad".to_string()],
        None
    )
    .is_err());
    assert!(spawn_suspended_console(
        Path::new(r"C:\Windows\System32\cmd.exe"),
        &[],
        Some(Path::new("bad\0dir"))
    )
    .is_err());
    assert!(read_remote_peb_and_oep(0).is_err());
    assert!(read_remote_peb_and_oep(-1).is_err());
}

#[test]
fn command_line_quoting_escapes_backslashes_quotes_and_empty_args() {
    let exe = Path::new(r"C:\Dir\Server.exe");
    let args = vec![
        String::new(),
        r#"a"b"#.to_string(),
        r"trailing\".to_string(),
        r#"slash\"quote"#.to_string(),
    ];
    let cmd = build_command_line(exe, &args);
    assert_eq!(
        cmd,
        r#""C:\Dir\Server.exe" "" "a\"b" trailing\ "slash\\\"quote""#
    );
}

#[test]
fn spawn_options_defaults_and_gui_mode_work() {
    assert_eq!(SpawnOptions::default(), SpawnOptions::console());
    assert!(SpawnOptions::console().create_console);
    assert!(!SpawnOptions::gui().create_console);

    let cmd = Path::new(r"C:\Windows\System32\cmd.exe");
    let args = vec!["/C".to_string(), "exit 0".to_string()];

    let proc_gui = spawn_suspended_gui(cmd, &args, None).expect("spawn_suspended_gui");
    let pe = read_remote_peb_and_oep(proc_gui.process_handle_raw()).expect("read PEB and OEP");
    assert_ne!(pe.oep, 0);
    proc_gui.resume().expect("resume gui process");
    assert_eq!(proc_gui.wait_exit(5000).expect("wait gui process"), Some(0));

    let proc_opts =
        spawn_suspended(cmd, &args, None, &SpawnOptions::gui()).expect("spawn_suspended(gui)");
    proc_opts.resume().expect("resume opts process");
    assert_eq!(
        proc_opts.wait_exit(5000).expect("wait opts process"),
        Some(0)
    );
}

#[test]
fn spawned_process_is_send_and_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<dh_win32::SpawnedProcess>();
}

#[test]
fn unicode_env_block_merges_case_insensitively_sorts_and_validates() {
    let base: Vec<(OsString, OsString)> = vec![
        (OsString::from("zeta"), OsString::from("1")),
        (OsString::from("STEAMAPPID"), OsString::from("999")),
        (OsString::from("Alpha"), OsString::from("base")),
    ];
    let overrides: Vec<(String, String)> = vec![
        ("SteamAppId".to_string(), "1418630".to_string()),
        ("SteamGameId".to_string(), "1418630".to_string()),
        ("DH_JA".to_string(), "日本語環境変数".to_string()),
    ];

    let block = build_unicode_environment_block(base, &overrides).expect("build env block");
    // Must end with double-NUL terminator.
    assert!(block.len() >= 2);
    assert_eq!(block[block.len() - 2], 0);
    assert_eq!(block[block.len() - 1], 0);

    // Parse entries back out from the UTF-16LE block.
    let entries: Vec<String> = block[..block.len() - 1]
        .split(|&c| c == 0)
        .filter(|s| !s.is_empty())
        .map(|s| String::from_utf16(s).expect("valid UTF-16 entry"))
        .collect();
    assert_eq!(
        entries,
        vec![
            "Alpha=base",
            "DH_JA=日本語環境変数",
            "SteamAppId=1418630",
            "SteamGameId=1418630",
            "zeta=1",
        ]
    );

    // Invalid keys/values must be rejected.
    assert!(build_unicode_environment_block(
        Vec::<(OsString, OsString)>::new(),
        &[(String::new(), "1".to_string())]
    )
    .is_err());
    assert!(build_unicode_environment_block(
        Vec::<(OsString, OsString)>::new(),
        &[("BAD=KEY".to_string(), "1".to_string())]
    )
    .is_err());
    assert!(build_unicode_environment_block(
        Vec::<(OsString, OsString)>::new(),
        &[("BAD\0KEY".to_string(), "1".to_string())]
    )
    .is_err());
    assert!(build_unicode_environment_block(
        Vec::<(OsString, OsString)>::new(),
        &[("GOOD_KEY".to_string(), "bad\0val".to_string())]
    )
    .is_err());
}

#[test]
fn spawn_suspended_passes_env_overrides_without_mutating_parent() {
    let temp_dir: PathBuf =
        std::env::temp_dir().join(format!("dh_win32_env_test_{}", std::process::id()));
    let _ = fs::remove_dir_all(&temp_dir);
    fs::create_dir_all(&temp_dir).expect("create temp dir");
    let out_file: PathBuf = temp_dir.join("env_out.txt");

    let mut options = SpawnOptions::gui();
    options.env_overrides = vec![
        ("SteamAppId".to_string(), "1418630".to_string()),
        ("SteamGameId".to_string(), "1418630".to_string()),
        ("DH_TEST_CUSTOM_KEY".to_string(), "OK_1418630".to_string()),
    ];

    let proc = spawn_suspended(
        Path::new(r"C:\Windows\System32\cmd.exe"),
        &[
            "/C".to_string(),
            "echo %SteamAppId%:%SteamGameId%:%DH_TEST_CUSTOM_KEY%:%SystemRoot%>env_out.txt"
                .to_string(),
        ],
        Some(&temp_dir),
        &options,
    )
    .expect("spawn cmd.exe with env overrides");
    proc.resume().expect("resume cmd.exe");
    assert_eq!(proc.wait_exit(5000).expect("wait cmd.exe"), Some(0));

    let content = fs::read_to_string(&out_file).expect("read child env output");
    let _ = fs::remove_dir_all(&temp_dir);
    assert!(
        content.starts_with("1418630:1418630:OK_1418630:"),
        "child should receive SteamAppId/SteamGameId/custom env overrides; got: {content:?}"
    );
    assert!(
        !content.trim().ends_with(':'),
        "inherited SystemRoot must still be present; got: {content:?}"
    );
    assert!(
        std::env::var("DH_TEST_CUSTOM_KEY").is_err(),
        "parent process environment must not be mutated"
    );
}

fn make_valid_dos_and_nt_headers() -> ([u8; DOS_HEADER_SIZE], [u8; NT_HEADER_READ_SIZE]) {
    let mut dos: [u8; DOS_HEADER_SIZE] = [0u8; DOS_HEADER_SIZE];
    dos[0..2].copy_from_slice(&DOS_MAGIC_MZ.to_le_bytes());
    dos[DOS_LFANEW_OFFSET..DOS_LFANEW_OFFSET + 4].copy_from_slice(&0x100u32.to_le_bytes());

    let mut nt: [u8; NT_HEADER_READ_SIZE] = [0u8; NT_HEADER_READ_SIZE];
    nt[NT_SIGNATURE_OFFSET..NT_SIGNATURE_OFFSET + 4].copy_from_slice(&PE_SIGNATURE.to_le_bytes());
    nt[NT_MACHINE_OFFSET..NT_MACHINE_OFFSET + 2]
        .copy_from_slice(&IMAGE_FILE_MACHINE_AMD64.to_le_bytes());
    nt[NT_SIZE_OF_OPTIONAL_HEADER_OFFSET..NT_SIZE_OF_OPTIONAL_HEADER_OFFSET + 2]
        .copy_from_slice(&0x00F0u16.to_le_bytes());
    nt[NT_OPTIONAL_MAGIC_OFFSET..NT_OPTIONAL_MAGIC_OFFSET + 2]
        .copy_from_slice(&PE32_PLUS_OPTIONAL_MAGIC.to_le_bytes());
    nt[NT_ADDRESS_OF_ENTRY_POINT_OFFSET..NT_ADDRESS_OF_ENTRY_POINT_OFFSET + 4]
        .copy_from_slice(&0x1234u32.to_le_bytes());
    nt[NT_SIZE_OF_IMAGE_OFFSET..NT_SIZE_OF_IMAGE_OFFSET + 4]
        .copy_from_slice(&0x0002_0000u32.to_le_bytes());
    nt[NT_SIZE_OF_HEADERS_OFFSET..NT_SIZE_OF_HEADERS_OFFSET + 4]
        .copy_from_slice(&0x0400u32.to_le_bytes());
    (dos, nt)
}

#[test]
fn pe_header_parser_validates_bounds_and_rejects_malformed_headers() {
    let (dos, nt) = make_valid_dos_and_nt_headers();
    let entry = resolve_pe32_plus_oep_from_headers(0x7FF0_0000, 0x0001_4000_0000, &dos, &nt)
        .expect("valid synthetic PE32+ headers");
    assert_eq!(entry.entry_point_rva, 0x1234);
    assert_eq!(entry.oep, 0x0001_4000_1234);

    // DOS header bounds: short slice, invalid magic, overlapping/zero/negative/huge e_lfanew.
    assert!(parse_dos_lfanew(&dos[..DOS_HEADER_SIZE - 1]).is_err());
    let mut bad_dos = dos;
    bad_dos[0] = 0;
    assert!(parse_dos_lfanew(&bad_dos).is_err());
    for bad_lfanew in [0u32, 0x10, 0x3F, MAX_REASONABLE_LFANEW + 1, 0xFFFF_FFF0] {
        let mut d = dos;
        d[DOS_LFANEW_OFFSET..DOS_LFANEW_OFFSET + 4].copy_from_slice(&bad_lfanew.to_le_bytes());
        assert!(
            parse_dos_lfanew(&d).is_err(),
            "e_lfanew {bad_lfanew:#x} must be rejected"
        );
    }

    // NT header bounds: short slice, bad PE sig, wrong machine, small optional header, PE32 magic,
    // zero OEP, OEP >= SizeOfImage, zero SizeOfImage, inconsistent SizeOfHeaders.
    assert!(parse_pe32_plus_entry_rva(&nt[..NT_HEADER_READ_SIZE - 1], 0x100).is_err());

    let mut bad_sig = nt;
    bad_sig[NT_SIGNATURE_OFFSET] = 0;
    assert!(parse_pe32_plus_entry_rva(&bad_sig, 0x100).is_err());

    let mut bad_machine = nt;
    bad_machine[NT_MACHINE_OFFSET..NT_MACHINE_OFFSET + 2].copy_from_slice(&0x014Cu16.to_le_bytes());
    assert!(parse_pe32_plus_entry_rva(&bad_machine, 0x100).is_err());

    let mut small_opt = nt;
    small_opt[NT_SIZE_OF_OPTIONAL_HEADER_OFFSET..NT_SIZE_OF_OPTIONAL_HEADER_OFFSET + 2]
        .copy_from_slice(&(MIN_OPTIONAL_HEADER64_SIZE - 1).to_le_bytes());
    assert!(parse_pe32_plus_entry_rva(&small_opt, 0x100).is_err());

    let mut pe32_magic = nt;
    pe32_magic[NT_OPTIONAL_MAGIC_OFFSET..NT_OPTIONAL_MAGIC_OFFSET + 2]
        .copy_from_slice(&0x010Bu16.to_le_bytes());
    assert!(parse_pe32_plus_entry_rva(&pe32_magic, 0x100).is_err());

    let mut zero_oep = nt;
    zero_oep[NT_ADDRESS_OF_ENTRY_POINT_OFFSET..NT_ADDRESS_OF_ENTRY_POINT_OFFSET + 4]
        .copy_from_slice(&0u32.to_le_bytes());
    assert!(parse_pe32_plus_entry_rva(&zero_oep, 0x100).is_err());

    let mut oob_oep = nt;
    oob_oep[NT_ADDRESS_OF_ENTRY_POINT_OFFSET..NT_ADDRESS_OF_ENTRY_POINT_OFFSET + 4]
        .copy_from_slice(&0x0002_0000u32.to_le_bytes());
    assert!(parse_pe32_plus_entry_rva(&oob_oep, 0x100).is_err());

    let mut zero_img = nt;
    zero_img[NT_SIZE_OF_IMAGE_OFFSET..NT_SIZE_OF_IMAGE_OFFSET + 4]
        .copy_from_slice(&0u32.to_le_bytes());
    assert!(parse_pe32_plus_entry_rva(&zero_img, 0x100).is_err());

    let mut tiny_headers = nt;
    tiny_headers[NT_SIZE_OF_HEADERS_OFFSET..NT_SIZE_OF_HEADERS_OFFSET + 4]
        .copy_from_slice(&0x100u32.to_le_bytes());
    assert!(parse_pe32_plus_entry_rva(&tiny_headers, 0x100).is_err());

    // Checked arithmetic overflow and null base/PEB rejection.
    assert!(resolve_pe32_plus_oep_from_headers(0, 0x1000, &dos, &nt).is_err());
    assert!(resolve_pe32_plus_oep_from_headers(0x1000, 0, &dos, &nt).is_err());
    assert!(resolve_pe32_plus_oep_from_headers(0x1000, u64::MAX - 0x20, &dos, &nt).is_err());
    assert!(resolve_pe32_plus_oep_from_headers(0x1000, u64::MAX - 0x500, &dos, &nt).is_err());

    // Empty cwd must also be rejected cleanly.
    assert!(spawn_suspended_console(
        Path::new(r"C:\Windows\System32\cmd.exe"),
        &[],
        Some(Path::new(""))
    )
    .is_err());
}

#[test]
fn alive_or_denied_and_filtered_env_block_and_detached_validation_work() {
    let my_pid: u32 = std::process::id();
    assert!(is_process_alive_or_denied(my_pid));
    assert!(!is_process_alive_or_denied(0));

    let base: Vec<(OsString, OsString)> = vec![
        (OsString::from("SteamAppId"), OsString::from("1418630")),
        (OsString::from("STEAMGAMEID"), OsString::from("1418630")),
        (OsString::from("KeepMe"), OsString::from("ok")),
    ];
    let block: Vec<u16> = build_unicode_environment_block_filtered(
        base,
        &[],
        &["steamappid", "SteamGameId", "SteamOverlayGameId"],
    )
    .expect("build filtered env block");
    let entries: Vec<String> = block[..block.len() - 1]
        .split(|&c| c == 0)
        .filter(|s| !s.is_empty())
        .map(|s| String::from_utf16(s).expect("valid UTF-16"))
        .collect();
    assert_eq!(entries, vec!["KeepMe=ok"]);

    // Empty block (both empty input and all-entries-stripped) must be exact double-NUL [0, 0].
    let empty_block: Vec<u16> =
        build_unicode_environment_block_filtered(Vec::<(OsString, OsString)>::new(), &[], &[])
            .expect("build empty env block");
    assert_eq!(empty_block, vec![0u16, 0u16]);
    let all_stripped: Vec<u16> = build_unicode_environment_block_filtered(
        vec![(OsString::from("SteamAppId"), OsString::from("1418630"))],
        &[],
        &["steamappid"],
    )
    .expect("build all-stripped env block");
    assert_eq!(all_stripped, vec![0u16, 0u16]);

    // Invalid strip keys must be rejected.
    assert!(build_unicode_environment_block_filtered(
        Vec::<(OsString, OsString)>::new(),
        &[],
        &[""]
    )
    .is_err());
    assert!(build_unicode_environment_block_filtered(
        Vec::<(OsString, OsString)>::new(),
        &[],
        &["BAD=KEY"]
    )
    .is_err());
    assert!(build_unicode_environment_block_filtered(
        Vec::<(OsString, OsString)>::new(),
        &[],
        &["BAD\0KEY"]
    )
    .is_err());

    // Detached spawn rejects invalid paths/args/cwd cleanly.
    assert!(spawn_detached_gui(Path::new(""), &[], None, &[]).is_err());
    assert!(spawn_detached_gui(
        Path::new(r"C:\Windows\System32\cmd.exe"),
        &["bad\0arg".to_string()],
        None,
        &[]
    )
    .is_err());

    // URI validation rejects malformed, padded, empty-target, or non-steam schemes without
    // touching ShellExecuteW.
    for bad_uri in [
        "",
        "not-a-uri",
        "://foo",
        "steam://",
        "file:///C:/Windows/win.ini",
        "ms-msdt://test",
        "http://example.com",
        "  steam://open/main",
        "steam://open/main  ",
        "steam://open/main with space",
        "steam://open/\0bad",
    ] {
        assert!(
            shell_open_uri(bad_uri).is_err(),
            "shell_open_uri must reject {bad_uri:?}"
        );
    }
}

#[test]
fn spawn_detached_gui_strips_selected_env_vars_and_returns_pid() {
    let temp_dir: PathBuf =
        std::env::temp_dir().join(format!("dh_win32_detached_test_{}", std::process::id()));
    let _ = fs::remove_dir_all(&temp_dir);
    fs::create_dir_all(&temp_dir).expect("create temp dir");
    let out_file: PathBuf = temp_dir.join("detached_out.txt");

    let pid: u32 = spawn_detached_gui(
        Path::new(r"C:\Windows\System32\cmd.exe"),
        &[
            "/C".to_string(),
            "echo %SystemRoot%>detached_out.txt".to_string(),
        ],
        Some(&temp_dir),
        &["SteamAppId", "SteamGameId"],
    )
    .expect("spawn_detached_gui cmd.exe");
    assert_ne!(pid, 0);

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while !out_file.is_file() && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    let content: String = fs::read_to_string(&out_file).expect("read detached child output");
    let _ = fs::remove_dir_all(&temp_dir);
    assert!(
        !content.trim().is_empty(),
        "detached child should inherit SystemRoot; got: {content:?}"
    );
}

#[test]
fn https_url_validation_accepts_safe_urls_and_rejects_malicious_inputs() {
    for good_url in [
        "https://dh.asashishi.com/",
        "https://dh.asashishi.com",
        "HTTPS://dh.asashishi.com/guide?tab=spells#totem",
        "https://github.com/AsaNeonSama/DH_Tool_JA/blob/main/LICENSE",
        "https://sub-1.example.co.jp:443/path/to_page.html",
    ] {
        assert!(
            validate_https_url(good_url).is_ok(),
            "validate_https_url must accept {good_url:?}"
        );
    }

    let oversized_url: String = format!("https://dh.asashishi.com/{}", "a".repeat(2100));
    let bad_urls: Vec<&str> = vec![
        "",
        "dh.asashishi.com",
        "://dh.asashishi.com/",
        "http://dh.asashishi.com/",
        "steam://open/main",
        "file:///C:/Windows/System32/cmd.exe",
        "javascript:alert(1)",
        "ms-msdt://test",
        "cmd.exe",
        "https://",
        "https:///only-path",
        "https://?query=1",
        "https://#frag",
        "https://localhost/",
        "https://.dh.asashishi.com/",
        "https://dh.asashishi.com./",
        "https://dh..asashishi.com/",
        "https://-bad.asashishi.com/",
        "https://bad-.asashishi.com/",
        "https://user@dh.asashishi.com/",
        "https://user:pass@dh.asashishi.com/",
        "https://dh.asashishi.com:/",
        "https://dh.asashishi.com:0/",
        "https://dh.asashishi.com:99999/",
        "https://dh.asashishi.com:abc/",
        "https://dh.asashishi.com:443:80/",
        "  https://dh.asashishi.com/",
        "https://dh.asashishi.com/  ",
        "https://dh.asashishi.com/with space",
        "https://dh.asashishi.com/\" --flag",
        "https://dh.asashishi.com/'quote'",
        "https://dh.asashishi.com/<script>",
        "https://dh.asashishi.com/|calc",
        "https://dh.asashishi.com/\\back",
        "https://dh.asashishi.com/`cmd`",
        "https://dh.asashishi.com/^caret",
        "https://dh.asashishi.com/{brace}",
        "https://dh.asashishi.com/\0nul",
        "https://dh.asashishi.com/\r\n",
        "https://dh.asashishi.com/日本語",
        oversized_url.as_str(),
    ];

    for bad_url in bad_urls {
        assert!(
            validate_https_url(bad_url).is_err(),
            "validate_https_url must reject {bad_url:?}"
        );
        // Must reject cleanly before ever reaching ShellExecuteW.
        assert!(
            shell_open_https_url(bad_url).is_err(),
            "shell_open_https_url must reject {bad_url:?}"
        );
    }
}
