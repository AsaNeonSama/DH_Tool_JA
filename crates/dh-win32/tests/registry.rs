use dh_win32::{read_reg_dword, read_reg_sz, RegRoot};

#[test]
fn read_reg_sz_and_dword_query_standard_windows_version_keys() {
    let subkey: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";

    let product_name: Option<String> = read_reg_sz(RegRoot::LocalMachine, subkey, "ProductName");
    assert!(
        product_name
            .as_deref()
            .is_some_and(|val: &str| !val.trim().is_empty()),
        "expected non-empty ProductName in HKLM\\{subkey}, got: {product_name:?}"
    );

    let major_ver: Option<u32> =
        read_reg_dword(RegRoot::LocalMachine, subkey, "CurrentMajorVersionNumber");
    assert!(
        major_ver.is_some_and(|v: u32| v >= 10),
        "expected Windows CurrentMajorVersionNumber >= 10, got: {major_ver:?}"
    );
}

#[test]
fn read_reg_sz_reads_and_auto_expands_reg_expand_sz_comspec() {
    let subkey: &str = r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment";
    let comspec: String =
        read_reg_sz(RegRoot::LocalMachine, subkey, "ComSpec").expect("read expanded ComSpec");
    assert!(
        !comspec.contains('%'),
        "REG_EXPAND_SZ ComSpec must be expanded without '%' tokens; got: {comspec:?}"
    );
    assert!(
        comspec.to_ascii_lowercase().ends_with("cmd.exe"),
        "expected expanded ComSpec to end with cmd.exe; got: {comspec:?}"
    );
}

#[test]
fn read_reg_rejects_missing_type_mismatch_and_interior_nuls() {
    let subkey: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";

    // Type mismatches must return None rather than garbled bytes.
    assert_eq!(
        read_reg_sz(RegRoot::LocalMachine, subkey, "CurrentMajorVersionNumber"),
        None
    );
    assert_eq!(
        read_reg_dword(RegRoot::LocalMachine, subkey, "ProductName"),
        None
    );

    // Missing keys/values return None.
    assert_eq!(
        read_reg_sz(
            RegRoot::CurrentUser,
            r"Software\DH_Tool_JA_NonExistent_Test_Key_99999",
            "MissingVal"
        ),
        None
    );
    assert_eq!(
        read_reg_dword(
            RegRoot::CurrentUser,
            r"Software\DH_Tool_JA_NonExistent_Test_Key_99999",
            "MissingDword"
        ),
        None
    );

    // Interior NULs are rejected cleanly.
    assert_eq!(read_reg_sz(RegRoot::LocalMachine, "bad\0key", "x"), None);
    assert_eq!(read_reg_sz(RegRoot::LocalMachine, subkey, "bad\0val"), None);
    assert_eq!(read_reg_dword(RegRoot::LocalMachine, "bad\0key", "x"), None);
    assert_eq!(
        read_reg_dword(RegRoot::LocalMachine, subkey, "bad\0val"),
        None
    );
}
