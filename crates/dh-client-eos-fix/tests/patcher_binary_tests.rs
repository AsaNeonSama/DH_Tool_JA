use std::fs;
use std::path::PathBuf;
use std::sync::atomic::AtomicUsize;

use dh_client_eos_fix::consts::patch::{
    ADD_LOBBY_ATTRIBUTE_PRIVATE_URI_TRAMPOLINE, ADD_LOBBY_ATTRIBUTE_PRIVATE_URI_TRAMPOLINE_LEN,
    DIRECT_PATCHES, ON_DESTROY_CLEAR_STARTED_TRAMPOLINE, ON_DESTROY_CLEAR_STARTED_TRAMPOLINE_LEN,
    ON_JOIN_RESET_URI_TRAMPOLINE, ON_JOIN_RESET_URI_TRAMPOLINE_LEN,
    ON_PARTICIPANTS_KEEP_MEMBERS_TRAMPOLINE, ON_PARTICIPANTS_KEEP_MEMBERS_TRAMPOLINE_LEN,
    OWNER_RESET_TRAMPOLINES, OWNER_RESET_TRAMPOLINE_LEN, PE_DOS_MAGIC, PE_LFANEW_OFFSET,
    PE_MIN_NT_BYTES, PE_NT_SIGNATURE, PE_OPTIONAL_HEADER_OFFSET, PE_OPT_MAGIC_PE32_PLUS,
    PE_SIZE_OF_IMAGE_OFFSET, POST_UPDATE_EMPTY_URI_RESET, POST_UPDATE_TRAMPOLINE_LEN,
    SET_LOBBY_ATTRIBUTES_MAX_LEN_TRAMPOLINE, SET_LOBBY_ATTR_MAX_LEN_TRAMPOLINE_LEN,
    SET_LOBBY_ATTR_SITE_LEN, SET_URI_START_TIME_TRAMPOLINE, SET_URI_START_TIME_TRAMPOLINE_LEN,
    TOTAL_PATCH_COUNT, X64_CALL_MEM_REL32_LEN, X64_CALL_REL32_LEN, X64_CALL_REL32_OPCODE,
    X64_JMP_MEM_REL32_OPCODES, X64_JMP_REL32_LEN, X64_JMP_REL32_OPCODE, X64_MOV_RCX_IMM64_PREFIX,
};
use dh_client_eos_fix::consts::proxy::{
    DSOUND_EXPORTS, DSOUND_EXPORT_COUNT, DSOUND_PROXY_THUNKS_ASM, WIN32_PATH_BUF_MAX,
};
use dh_client_eos_fix::{
    align_down, align_up, apply_direct_patch_in_buffer, compute_rip_rel32,
    encode_add_lobby_attribute_private_uri_trampoline, encode_call_rel32,
    encode_jmp_indirect_rel32, encode_jmp_rel32, encode_on_destroy_clear_started_trampoline,
    encode_on_join_reset_uri_trampoline, encode_on_participants_keep_members_trampoline,
    encode_owner_reset_trampoline, encode_post_update_empty_uri_trampoline,
    encode_set_lobby_attributes_max_len_trampoline, encode_set_uri_start_time_trampoline,
    format_system_dll_path_wide, is_target_process_path, parse_pe_size_of_image,
    resolve_checked_image_range, resolve_checked_image_rva, select_export_target, BytePatch,
    PatchOutcome, TrampolineError,
};

#[test]
fn target_process_name_matching_is_case_insensitive_and_strict() {
    assert!(is_target_process_path("DreadHunger-Win64-Shipping.exe"));
    assert!(is_target_process_path("dreadhunger-win64-shipping.exe"));
    assert!(is_target_process_path(
        r"DreadHunger\Binaries\Win64\DreadHunger-Win64-Shipping.exe"
    ));
    assert!(is_target_process_path(
        "DreadHunger/Binaries/Win64/DREADHUNGER-WIN64-SHIPPING.EXE\0"
    ));

    assert!(!is_target_process_path(
        "DreadHungerServer-Win64-Shipping.exe"
    ));
    assert!(!is_target_process_path("DH_ServerLauncher_JA.exe"));
    assert!(!is_target_process_path("DH_ClientLauncher_JA.exe"));
    assert!(!is_target_process_path("notepad.exe"));
    assert!(!is_target_process_path(""));
}

#[test]
fn direct_patch_definitions_have_consistent_lengths_and_distinct_bytes() {
    for patch in &DIRECT_PATCHES {
        assert_eq!(
            patch.expected.len(),
            patch.replacement.len(),
            "length mismatch for {}",
            patch.name
        );
        assert!(
            !patch.expected.is_empty(),
            "empty expected slice for {}",
            patch.name
        );
        assert_ne!(
            patch.expected, patch.replacement,
            "no-op patch for {}",
            patch.name
        );
    }
}

#[test]
fn direct_patch_buffer_verifies_applies_and_is_idempotent() {
    let sample_patch: BytePatch = BytePatch {
        name: "test_patch",
        rva: 16,
        expected: &[0x0F, 0x9E, 0xC0],
        replacement: &[0x30, 0xC0, 0x90],
    };

    let mut buf: Vec<u8> = vec![0x90u8; 64];
    buf[16..19].copy_from_slice(sample_patch.expected);

    assert_eq!(
        apply_direct_patch_in_buffer(&mut buf, &sample_patch),
        PatchOutcome::Applied
    );
    assert_eq!(&buf[16..19], sample_patch.replacement);

    assert_eq!(
        apply_direct_patch_in_buffer(&mut buf, &sample_patch),
        PatchOutcome::AlreadyApplied
    );
}

#[test]
fn direct_patch_skips_on_mismatch_or_out_of_bounds_without_mutating() {
    let sample_patch: BytePatch = BytePatch {
        name: "test_patch",
        rva: 8,
        expected: &[0x85, 0xC0],
        replacement: &[0x0C, 0x01],
    };

    let mut mismatched: Vec<u8> = vec![0xAAu8; 32];
    mismatched[8] = 0x85;
    mismatched[9] = 0xC9;
    let snapshot: Vec<u8> = mismatched.clone();

    assert_eq!(
        apply_direct_patch_in_buffer(&mut mismatched, &sample_patch),
        PatchOutcome::SignatureMismatch
    );
    assert_eq!(mismatched, snapshot);

    let mut tiny: Vec<u8> = vec![0x00u8; 9];
    assert_eq!(
        apply_direct_patch_in_buffer(&mut tiny, &sample_patch),
        PatchOutcome::OutOfBounds
    );
}

#[test]
fn direct_patch_in_buffer_rejects_empty_mismatched_len_and_overflow_rva() {
    let mut buf: Vec<u8> = vec![0x90u8; 32];
    let empty_patch: BytePatch = BytePatch {
        name: "empty",
        rva: 0,
        expected: &[],
        replacement: &[],
    };
    assert_eq!(
        apply_direct_patch_in_buffer(&mut buf, &empty_patch),
        PatchOutcome::SignatureMismatch
    );

    let bad_len_patch: BytePatch = BytePatch {
        name: "bad_len",
        rva: 0,
        expected: &[0x90, 0x90],
        replacement: &[0xCC],
    };
    assert_eq!(
        apply_direct_patch_in_buffer(&mut buf, &bad_len_patch),
        PatchOutcome::SignatureMismatch
    );

    let overflow_patch: BytePatch = BytePatch {
        name: "overflow_rva",
        rva: usize::MAX,
        expected: &[0x90],
        replacement: &[0xCC],
    };
    assert_eq!(
        apply_direct_patch_in_buffer(&mut buf, &overflow_patch),
        PatchOutcome::OutOfBounds
    );
}

#[test]
fn all_trampoline_expected_call_bytes_match_target_rvas() {
    let base: usize = 0x1_4000_0000;

    let post_update_encoded: [u8; X64_CALL_REL32_LEN] = encode_call_rel32(
        base + POST_UPDATE_EMPTY_URI_RESET.call_site_rva,
        base + POST_UPDATE_EMPTY_URI_RESET.original_get_rva,
    )
    .unwrap();
    assert_eq!(
        post_update_encoded,
        POST_UPDATE_EMPTY_URI_RESET.expected_call_bytes
    );

    for spec in &OWNER_RESET_TRAMPOLINES {
        let encoded: [u8; X64_CALL_REL32_LEN] =
            encode_call_rel32(base + spec.call_site_rva, base + spec.is_session_owner_rva).unwrap();
        assert_eq!(
            encoded, spec.expected_call_bytes,
            "call bytes mismatch for {}",
            spec.name
        );
    }

    let set_uri_encoded: [u8; X64_CALL_REL32_LEN] = encode_call_rel32(
        base + SET_URI_START_TIME_TRAMPOLINE.call_site_rva,
        base + SET_URI_START_TIME_TRAMPOLINE.update_session_rva,
    )
    .unwrap();
    assert_eq!(
        set_uri_encoded,
        SET_URI_START_TIME_TRAMPOLINE.expected_call_bytes
    );

    let priv_call_bytes: [u8; X64_CALL_MEM_REL32_LEN] =
        ADD_LOBBY_ATTRIBUTE_PRIVATE_URI_TRAMPOLINE.expected_call_bytes;
    assert_eq!(&priv_call_bytes[0..2], &[0xFF, 0x15]);
    let priv_rel32: i32 = i32::from_le_bytes([
        priv_call_bytes[2],
        priv_call_bytes[3],
        priv_call_bytes[4],
        priv_call_bytes[5],
    ]);
    let resolved_iat: usize = (ADD_LOBBY_ATTRIBUTE_PRIVATE_URI_TRAMPOLINE.call_site_rva
        + X64_CALL_MEM_REL32_LEN)
        .wrapping_add_signed(isize::try_from(priv_rel32).unwrap());
    assert_eq!(
        resolved_iat,
        ADD_LOBBY_ATTRIBUTE_PRIVATE_URI_TRAMPOLINE.iat_slot_rva
    );

    let destroy_encoded: [u8; X64_CALL_REL32_LEN] = encode_call_rel32(
        base + ON_DESTROY_CLEAR_STARTED_TRAMPOLINE.call_site_rva,
        base + ON_DESTROY_CLEAR_STARTED_TRAMPOLINE.original_callee_rva,
    )
    .unwrap();
    assert_eq!(
        destroy_encoded,
        ON_DESTROY_CLEAR_STARTED_TRAMPOLINE.expected_call_bytes
    );

    let join_encoded: [u8; X64_CALL_REL32_LEN] = encode_call_rel32(
        base + ON_JOIN_RESET_URI_TRAMPOLINE.call_site_rva,
        base + ON_JOIN_RESET_URI_TRAMPOLINE.update_session_rva,
    )
    .unwrap();
    assert_eq!(
        join_encoded,
        ON_JOIN_RESET_URI_TRAMPOLINE.expected_call_bytes
    );

    let participants_encoded: [u8; X64_CALL_REL32_LEN] = encode_call_rel32(
        base + ON_PARTICIPANTS_KEEP_MEMBERS_TRAMPOLINE.call_site_rva,
        base + ON_PARTICIPANTS_KEEP_MEMBERS_TRAMPOLINE.is_lobby_map_rva,
    )
    .unwrap();
    assert_eq!(
        participants_encoded,
        ON_PARTICIPANTS_KEEP_MEMBERS_TRAMPOLINE.expected_call_bytes
    );

    assert_eq!(
        SET_LOBBY_ATTRIBUTES_MAX_LEN_TRAMPOLINE
            .expected_site_bytes
            .len(),
        SET_LOBBY_ATTR_SITE_LEN
    );
    assert_eq!(
        &SET_LOBBY_ATTRIBUTES_MAX_LEN_TRAMPOLINE.expected_site_bytes[20..22],
        &[0xFF, 0x15]
    );

    let too_far: usize = base + 0x0001_0000_0000;
    assert_eq!(
        encode_call_rel32(base, too_far),
        Err(TrampolineError::DisplacementOutOfRange)
    );
    assert_eq!(
        encode_jmp_rel32(base, too_far),
        Err(TrampolineError::DisplacementOutOfRange)
    );
    assert_eq!(
        encode_jmp_indirect_rel32(base, too_far),
        Err(TrampolineError::DisplacementOutOfRange)
    );
    assert_eq!(
        encode_set_lobby_attributes_max_len_trampoline(0),
        Err(TrampolineError::AddressOverflow)
    );
}

#[test]
fn compute_rip_rel32_enforces_exact_i32_and_overflow_bounds() {
    let base: usize = 0x1_4000_0000;
    let next_rip: usize = base + X64_CALL_REL32_LEN;
    let max_pos: usize = next_rip + usize::try_from(i32::MAX).unwrap();
    let min_neg: usize = next_rip - (usize::try_from(i32::MAX).unwrap() + 1);

    assert_eq!(
        compute_rip_rel32(base, X64_CALL_REL32_LEN, max_pos),
        Ok(i32::MAX)
    );
    assert_eq!(
        compute_rip_rel32(base, X64_CALL_REL32_LEN, min_neg),
        Ok(i32::MIN)
    );
    assert_eq!(
        compute_rip_rel32(base, X64_CALL_REL32_LEN, max_pos + 1),
        Err(TrampolineError::DisplacementOutOfRange)
    );
    assert_eq!(
        compute_rip_rel32(base, X64_CALL_REL32_LEN, min_neg - 1),
        Err(TrampolineError::DisplacementOutOfRange)
    );
    assert_eq!(
        compute_rip_rel32(usize::MAX - 2, X64_CALL_REL32_LEN, base),
        Err(TrampolineError::AddressOverflow)
    );
}

#[test]
fn trampoline_encoders_reject_address_overflow_and_out_of_range_targets() {
    let near_max: usize = usize::MAX - 4;
    let base: usize = 0x1_4000_0000;
    let far: usize = base + 0x0002_0000_0000;

    assert_eq!(
        encode_post_update_empty_uri_trampoline(near_max, base, base, base),
        Err(TrampolineError::AddressOverflow)
    );
    assert_eq!(
        encode_owner_reset_trampoline(near_max, base, base, base),
        Err(TrampolineError::AddressOverflow)
    );
    assert_eq!(
        encode_set_uri_start_time_trampoline(near_max, base, base),
        Err(TrampolineError::AddressOverflow)
    );
    assert_eq!(
        encode_add_lobby_attribute_private_uri_trampoline(near_max, base),
        Err(TrampolineError::AddressOverflow)
    );
    assert_eq!(
        encode_on_destroy_clear_started_trampoline(near_max, base),
        Err(TrampolineError::AddressOverflow)
    );
    assert_eq!(
        encode_on_join_reset_uri_trampoline(near_max, base, base, base),
        Err(TrampolineError::AddressOverflow)
    );
    assert_eq!(
        encode_on_participants_keep_members_trampoline(near_max, base),
        Err(TrampolineError::AddressOverflow)
    );

    assert_eq!(
        encode_on_destroy_clear_started_trampoline(base, far),
        Err(TrampolineError::DisplacementOutOfRange)
    );
    assert_eq!(
        encode_on_participants_keep_members_trampoline(base, far),
        Err(TrampolineError::DisplacementOutOfRange)
    );
}

#[test]
fn total_patch_count_matches_active_feature_plan() {
    #[cfg(not(feature = "private-uri"))]
    assert_eq!(TOTAL_PATCH_COUNT, 19);

    #[cfg(feature = "private-uri")]
    assert_eq!(TOTAL_PATCH_COUNT, 20);
}

#[test]
fn encoded_trampolines_resolve_all_internal_rel32_callees() {
    let base: usize = 0x1_4000_0000;
    let tramp: usize = base + 0x0600_0000;
    let get_fn: usize = base + POST_UPDATE_EMPTY_URI_RESET.original_get_rva;
    let get_gi: usize = base + POST_UPDATE_EMPTY_URI_RESET.get_game_instance_rva;
    let reset_uri: usize = base + POST_UPDATE_EMPTY_URI_RESET.reset_uri_rva;
    let is_owner: usize = base + OWNER_RESET_TRAMPOLINES[0].is_session_owner_rva;

    let pu_stub: [u8; POST_UPDATE_TRAMPOLINE_LEN] =
        encode_post_update_empty_uri_trampoline(tramp, get_fn, get_gi, reset_uri).unwrap();
    assert_eq!(pu_stub[0x06], X64_CALL_REL32_OPCODE);
    assert_eq!(pu_stub[0x21], X64_CALL_REL32_OPCODE);
    assert_eq!(pu_stub[0x2E], X64_CALL_REL32_OPCODE);

    let owner_stub: [u8; OWNER_RESET_TRAMPOLINE_LEN] =
        encode_owner_reset_trampoline(tramp, is_owner, get_gi, reset_uri).unwrap();
    assert_eq!(owner_stub[0x10], X64_CALL_REL32_OPCODE);
    assert_eq!(owner_stub[0x1C], X64_CALL_REL32_OPCODE);
    assert_eq!(owner_stub[0x29], X64_CALL_REL32_OPCODE);

    let utc_now: usize = base + SET_URI_START_TIME_TRAMPOLINE.utc_now_rva;
    let update_session: usize = base + SET_URI_START_TIME_TRAMPOLINE.update_session_rva;
    let set_uri_stub: [u8; SET_URI_START_TIME_TRAMPOLINE_LEN] =
        encode_set_uri_start_time_trampoline(tramp, utc_now, update_session).unwrap();
    assert_eq!(set_uri_stub[0x17], X64_CALL_REL32_OPCODE);
    assert_eq!(set_uri_stub[0x51], X64_CALL_REL32_OPCODE);

    let iat_slot: usize = base + ADD_LOBBY_ATTRIBUTE_PRIVATE_URI_TRAMPOLINE.iat_slot_rva;
    let priv_stub: [u8; ADD_LOBBY_ATTRIBUTE_PRIVATE_URI_TRAMPOLINE_LEN] =
        encode_add_lobby_attribute_private_uri_trampoline(tramp, iat_slot).unwrap();
    assert_eq!(&priv_stub[0x45..0x47], &X64_JMP_MEM_REL32_OPCODES);
    let disp: i32 = i32::from_le_bytes([
        priv_stub[0x47],
        priv_stub[0x48],
        priv_stub[0x49],
        priv_stub[0x4A],
    ]);
    let resolved_iat: usize =
        (tramp + 0x45 + X64_CALL_MEM_REL32_LEN).wrapping_add_signed(isize::try_from(disp).unwrap());
    assert_eq!(resolved_iat, iat_slot);

    let rw_buf: usize = 0x0000_0234_5678_9000usize;
    let attr_stub: [u8; SET_LOBBY_ATTR_MAX_LEN_TRAMPOLINE_LEN] =
        encode_set_lobby_attributes_max_len_trampoline(rw_buf).unwrap();
    assert_eq!(&attr_stub[0x00..0x02], &X64_MOV_RCX_IMM64_PREFIX);
    assert_eq!(
        u64::from_le_bytes(attr_stub[0x02..0x0A].try_into().unwrap()),
        u64::try_from(rw_buf).unwrap()
    );
    assert_eq!(attr_stub[SET_LOBBY_ATTR_MAX_LEN_TRAMPOLINE_LEN - 1], 0xC3);

    let resolve_rel32 = |stub: &[u8], offset: usize, expected_opcode: u8| -> usize {
        assert_eq!(stub[offset], expected_opcode);
        let rel: i32 = i32::from_le_bytes([
            stub[offset + 1],
            stub[offset + 2],
            stub[offset + 3],
            stub[offset + 4],
        ]);
        (tramp + offset + X64_JMP_REL32_LEN).wrapping_add_signed(isize::try_from(rel).unwrap())
    };

    let destroy_callee: usize = base + ON_DESTROY_CLEAR_STARTED_TRAMPOLINE.original_callee_rva;
    let destroy_stub: [u8; ON_DESTROY_CLEAR_STARTED_TRAMPOLINE_LEN] =
        encode_on_destroy_clear_started_trampoline(tramp, destroy_callee).unwrap();
    assert_eq!(
        resolve_rel32(&destroy_stub, 0x0C, X64_JMP_REL32_OPCODE),
        destroy_callee
    );

    let join_stub: [u8; ON_JOIN_RESET_URI_TRAMPOLINE_LEN] =
        encode_on_join_reset_uri_trampoline(tramp, get_gi, reset_uri, update_session).unwrap();
    assert_eq!(
        resolve_rel32(&join_stub, 0x09, X64_CALL_REL32_OPCODE),
        get_gi
    );
    assert_eq!(
        resolve_rel32(&join_stub, 0x16, X64_CALL_REL32_OPCODE),
        reset_uri
    );
    assert_eq!(
        resolve_rel32(&join_stub, 0x24, X64_JMP_REL32_OPCODE),
        update_session
    );

    let is_lobby_map: usize = base + ON_PARTICIPANTS_KEEP_MEMBERS_TRAMPOLINE.is_lobby_map_rva;
    let participants_stub: [u8; ON_PARTICIPANTS_KEEP_MEMBERS_TRAMPOLINE_LEN] =
        encode_on_participants_keep_members_trampoline(tramp, is_lobby_map).unwrap();
    assert_eq!(
        resolve_rel32(&participants_stub, 0x0F, X64_JMP_REL32_OPCODE),
        is_lobby_map
    );
}

fn build_synthetic_pe32_plus_header(lfanew: u32, size_of_image: u32) -> Vec<u8> {
    let Ok(lfanew_usize): Result<usize, std::num::TryFromIntError> = usize::try_from(lfanew) else {
        panic!("lfanew must fit in usize");
    };
    let mut header: Vec<u8> = vec![0u8; 0x200];
    header[0..2].copy_from_slice(&PE_DOS_MAGIC.to_le_bytes());
    header[PE_LFANEW_OFFSET..PE_LFANEW_OFFSET + 4].copy_from_slice(&lfanew.to_le_bytes());
    header[lfanew_usize..lfanew_usize + 4].copy_from_slice(&PE_NT_SIGNATURE.to_le_bytes());
    let opt: usize = lfanew_usize + PE_OPTIONAL_HEADER_OFFSET;
    header[opt..opt + 2].copy_from_slice(&PE_OPT_MAGIC_PE32_PLUS.to_le_bytes());
    let size_off: usize = opt + PE_SIZE_OF_IMAGE_OFFSET;
    header[size_off..size_off + 4].copy_from_slice(&size_of_image.to_le_bytes());
    header
}

#[test]
fn parse_pe_size_of_image_handles_valid_and_invalid_headers() {
    let mut header: Vec<u8> = build_synthetic_pe32_plus_header(0x80, 0x0500_0000);
    assert_eq!(parse_pe_size_of_image(&header), Some(0x0500_0000));

    header[0] = 0x00;
    assert_eq!(parse_pe_size_of_image(&header), None);
}

#[test]
fn parse_pe_size_of_image_rejects_truncated_corrupt_and_tiny_headers() {
    assert_eq!(parse_pe_size_of_image(&[]), None);
    assert_eq!(parse_pe_size_of_image(&[0x4D, 0x5A]), None);

    let mut bad_nt: Vec<u8> = build_synthetic_pe32_plus_header(0x80, 0x0500_0000);
    bad_nt[0x80] = 0x00;
    assert_eq!(parse_pe_size_of_image(&bad_nt), None);

    let mut pe32_magic: Vec<u8> = build_synthetic_pe32_plus_header(0x80, 0x0500_0000);
    let opt: usize = 0x80 + PE_OPTIONAL_HEADER_OFFSET;
    pe32_magic[opt..opt + 2].copy_from_slice(&0x010Bu16.to_le_bytes());
    assert_eq!(parse_pe_size_of_image(&pe32_magic), None);

    let mut huge_lfanew: Vec<u8> = build_synthetic_pe32_plus_header(0x80, 0x0500_0000);
    huge_lfanew[PE_LFANEW_OFFSET..PE_LFANEW_OFFSET + 4].copy_from_slice(&u32::MAX.to_le_bytes());
    assert_eq!(parse_pe_size_of_image(&huge_lfanew), None);

    let zero_img: Vec<u8> = build_synthetic_pe32_plus_header(0x80, 0);
    assert_eq!(parse_pe_size_of_image(&zero_img), None);

    let smaller_than_headers: Vec<u8> =
        build_synthetic_pe32_plus_header(0x80, u32::try_from(0x80 + PE_MIN_NT_BYTES - 1).unwrap());
    assert_eq!(parse_pe_size_of_image(&smaller_than_headers), None);
}

#[test]
fn resolve_checked_image_range_guards_zero_overflow_and_bounds() {
    let base: usize = 0x1_4000_0000;
    let img: usize = 0x0500_0000;

    assert_eq!(resolve_checked_image_range(0, img, 0x1000, 5), None);
    assert_eq!(resolve_checked_image_range(base, 0, 0, 5), None);
    assert_eq!(resolve_checked_image_range(base, img, 0x1000, 0), None);
    assert_eq!(
        resolve_checked_image_range(base, img, img - 5, 5),
        Some(base + img - 5)
    );
    assert_eq!(resolve_checked_image_range(base, img, img - 4, 5), None);
    assert_eq!(resolve_checked_image_range(base, img, usize::MAX, 1), None);
    assert_eq!(
        resolve_checked_image_range(usize::MAX - 2, 0x100, 1, 5),
        None
    );

    assert_eq!(
        resolve_checked_image_rva(base, img, img - 1),
        Some(base + img - 1)
    );
    assert_eq!(resolve_checked_image_rva(base, img, img), None);
}

#[test]
fn format_system_dll_path_wide_handles_valid_and_malformed_inputs() {
    let dir_no_slash: Vec<u16> = r"C:\Windows\System32".encode_utf16().collect();
    let expected: Vec<u16> = "C:\\Windows\\System32\\dsound.dll\0"
        .encode_utf16()
        .collect();
    assert_eq!(
        format_system_dll_path_wide(&dir_no_slash, "dsound.dll"),
        Some(expected.clone())
    );

    let dir_with_slash: Vec<u16> = r"C:\Windows\System32\".encode_utf16().collect();
    assert_eq!(
        format_system_dll_path_wide(&dir_with_slash, "dsound.dll"),
        Some(expected)
    );

    assert_eq!(format_system_dll_path_wide(&[], "dsound.dll"), None);
    assert_eq!(format_system_dll_path_wide(&dir_no_slash, ""), None);

    let mut embedded_nul: Vec<u16> = dir_no_slash.clone();
    embedded_nul.push(0);
    assert_eq!(
        format_system_dll_path_wide(&embedded_nul, "dsound.dll"),
        None
    );
    assert_eq!(
        format_system_dll_path_wide(&dir_no_slash, "dsound\0.dll"),
        None
    );
    assert_eq!(
        format_system_dll_path_wide(&dir_no_slash, r"..\dsound.dll"),
        None
    );
    assert_eq!(
        format_system_dll_path_wide(&dir_no_slash, "sub/dsound.dll"),
        None
    );

    let oversized_dir: Vec<u16> = vec![u16::from(b'A'); WIN32_PATH_BUF_MAX];
    assert_eq!(
        format_system_dll_path_wide(&oversized_dir, "dsound.dll"),
        None
    );
}

#[test]
fn select_export_target_guards_null_and_oob_slots() {
    let slots: [AtomicUsize; 2] = [AtomicUsize::new(0), AtomicUsize::new(0x1234_5678)];
    let fallback: usize = 0xDEAD_BEEF;

    assert_eq!(select_export_target(&slots, 0, fallback), fallback);
    assert_eq!(select_export_target(&slots, 1, fallback), 0x1234_5678);
    assert_eq!(select_export_target(&slots, 2, fallback), fallback);
    assert_eq!(select_export_target(&slots, usize::MAX, fallback), fallback);
}

#[cfg(windows)]
#[test]
fn virtual_protect_guard_restores_protection_on_drop_and_unwind() {
    use std::ffi::c_void;
    use windows::Win32::System::Memory::{
        VirtualQuery, MEMORY_BASIC_INFORMATION, PAGE_EXECUTE_READWRITE, PAGE_PROTECTION_FLAGS,
        PAGE_READONLY,
    };

    use dh_client_eos_fix::{OwnedVirtualPage, VirtualProtectGuard};

    let page: OwnedVirtualPage =
        OwnedVirtualPage::allocate_private_rw(0x1000).expect("allocate private RW page");
    let addr: usize = page.addr();

    let query_protect = |target: usize| -> PAGE_PROTECTION_FLAGS {
        let mut mbi: MEMORY_BASIC_INFORMATION = MEMORY_BASIC_INFORMATION::default();
        // SAFETY: `VirtualQuery` is read-only.
        let queried: usize = unsafe {
            VirtualQuery(
                Some(target as *const c_void),
                &raw mut mbi,
                std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
            )
        };
        assert!(queried > 0);
        mbi.Protect
    };

    // First lock the page to PAGE_READONLY, then verify VirtualProtectGuard restores PAGE_READONLY
    // even when a panic unwinds while the guard is held.
    // SAFETY: `addr..addr + 0x1000` is a private committed page owned by `page`.
    let ro_guard: VirtualProtectGuard =
        unsafe { VirtualProtectGuard::acquire(addr, 0x1000, PAGE_READONLY) }
            .expect("acquire PAGE_READONLY");
    assert_eq!(query_protect(addr), PAGE_READONLY);

    let unwind_result: Result<(), Box<dyn std::any::Any + Send>> = std::panic::catch_unwind(|| {
        // SAFETY: Temporarily elevates our private test page to RWX and panics before explicit restore.
        let inner_guard: VirtualProtectGuard =
            unsafe { VirtualProtectGuard::acquire(addr, 0x1000, PAGE_EXECUTE_READWRITE) }
                .expect("acquire PAGE_EXECUTE_READWRITE");
        assert_eq!(inner_guard.old_protect(), PAGE_READONLY);
        assert_eq!(query_protect(addr), PAGE_EXECUTE_READWRITE);
        panic!("simulated failure while holding VirtualProtectGuard");
    });
    assert!(unwind_result.is_err());
    assert_eq!(
        query_protect(addr),
        PAGE_READONLY,
        "VirtualProtectGuard must restore PAGE_READONLY during panic unwind"
    );

    assert!(ro_guard.restore());
    // Reject invalid zero addr/len without panicking.
    // SAFETY: Testing guard argument validation on null/zero inputs.
    assert!(unsafe { VirtualProtectGuard::acquire(0, 0x1000, PAGE_READONLY) }.is_none());
    // SAFETY: Testing guard argument validation on zero length.
    assert!(unsafe { VirtualProtectGuard::acquire(addr, 0, PAGE_READONLY) }.is_none());

    drop(page);
}

#[cfg(windows)]
#[test]
fn owned_virtual_page_frees_on_drop_and_stays_mapped_when_defused() {
    use std::ffi::c_void;
    use windows::Win32::System::Memory::{
        VirtualFree, VirtualQuery, MEMORY_BASIC_INFORMATION, MEM_COMMIT, MEM_FREE, MEM_RELEASE,
    };

    use dh_client_eos_fix::{apply_client_patches_if_target, OwnedVirtualPage, PatchReport};

    assert!(OwnedVirtualPage::allocate_private_rw(0).is_none());

    let query_state = |target: usize| -> windows::Win32::System::Memory::VIRTUAL_ALLOCATION_TYPE {
        let mut mbi: MEMORY_BASIC_INFORMATION = MEMORY_BASIC_INFORMATION::default();
        // SAFETY: `VirtualQuery` is read-only.
        let queried: usize = unsafe {
            VirtualQuery(
                Some(target as *const c_void),
                &raw mut mbi,
                std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
            )
        };
        assert!(queried > 0);
        mbi.State
    };

    let auto_freed_addr: usize = {
        let page: OwnedVirtualPage =
            OwnedVirtualPage::allocate_private_rw(0x1000).expect("allocate page");
        let addr: usize = page.addr();
        assert_eq!(query_state(addr), MEM_COMMIT);
        addr
    };
    assert_eq!(query_state(auto_freed_addr), MEM_FREE);

    let defused_page: OwnedVirtualPage =
        OwnedVirtualPage::allocate_private_rw(0x1000).expect("allocate defused page");
    let raw_addr: usize = defused_page.defuse();
    assert_eq!(query_state(raw_addr), MEM_COMMIT);
    // SAFETY: Releasing the explicitly defused test page.
    unsafe {
        VirtualFree(raw_addr as *mut c_void, 0, MEM_RELEASE).expect("VirtualFree");
    }

    let report: PatchReport = apply_client_patches_if_target();
    assert!(!report.target_matched);
    assert_eq!(report.applied, 0);
    assert_eq!(report.already_applied, 0);
    assert_eq!(report.skipped, 0);
}

#[test]
fn alignment_helpers_and_export_table_invariants_hold() {
    assert_eq!(align_up(0x1000, 0x10000), Some(0x10000));
    assert_eq!(align_up(0x10000, 0x10000), Some(0x10000));
    assert_eq!(align_down(0x1FFFF, 0x10000), Some(0x10000));
    assert_eq!(align_up(1, 0), None);
    assert_eq!(align_down(1, 0), None);
    assert_eq!(align_up(usize::MAX, 0x1000), None);

    assert_eq!(DSOUND_EXPORTS.len(), DSOUND_EXPORT_COUNT);
    assert!(DSOUND_PROXY_THUNKS_ASM.contains("dh_dsound_lazy_resolve_common:"));
    assert!(DSOUND_PROXY_THUNKS_ASM.contains("lea rax, [rip + {missing}]"));
    for (idx, spec) in DSOUND_EXPORTS.iter().enumerate() {
        assert_eq!(spec.index, idx);
        assert_eq!(usize::from(spec.ordinal), idx + 1);
        assert_eq!(spec.c_name.to_str().unwrap(), spec.name);
    }
}

/// Optional read-only check against the local reference client binary when present in the
/// parent workspace (never modifies `references/` and cleanly skips if absent, e.g. in CI).
#[test]
fn reference_client_binary_matches_all_expected_patch_signatures_if_present() {
    let manifest_dir: PathBuf = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let ref_exe: PathBuf = manifest_dir
        .join("..")
        .join("..")
        .join("..")
        .join("references")
        .join("WindowsClient")
        .join("DreadHunger-Win64-Shipping.exe");

    if !ref_exe.is_file() {
        return;
    }

    let raw: Vec<u8> = fs::read(&ref_exe).expect("read reference client exe");
    let lfanew: usize = u32::from_le_bytes(
        raw[PE_LFANEW_OFFSET..PE_LFANEW_OFFSET + 4]
            .try_into()
            .unwrap(),
    ) as usize;
    let num_sections: usize = usize::from(u16::from_le_bytes(
        raw[lfanew + 6..lfanew + 8].try_into().unwrap(),
    ));
    let opt_size: usize = usize::from(u16::from_le_bytes(
        raw[lfanew + 20..lfanew + 22].try_into().unwrap(),
    ));
    let sec_table: usize = lfanew + 24 + opt_size;

    let mut sections: Vec<(usize, usize, usize, usize)> = Vec::with_capacity(num_sections);
    for i in 0..num_sections {
        let off: usize = sec_table + i * 40;
        let vsize: usize = u32::from_le_bytes(raw[off + 8..off + 12].try_into().unwrap()) as usize;
        let vaddr: usize = u32::from_le_bytes(raw[off + 12..off + 16].try_into().unwrap()) as usize;
        let rsize: usize = u32::from_le_bytes(raw[off + 16..off + 20].try_into().unwrap()) as usize;
        let rptr: usize = u32::from_le_bytes(raw[off + 20..off + 24].try_into().unwrap()) as usize;
        sections.push((vaddr, vsize, rptr, rsize));
    }

    let rva_to_file = |rva: usize, len: usize| -> Option<&[u8]> {
        for &(vaddr, vsize, rptr, rsize) in &sections {
            let span: usize = vsize.max(rsize);
            if rva >= vaddr && rva + len <= vaddr + span {
                let fo: usize = rptr + (rva - vaddr);
                return raw.get(fo..fo + len);
            }
        }
        None
    };

    for patch in &DIRECT_PATCHES {
        let actual: &[u8] = rva_to_file(patch.rva, patch.expected.len())
            .unwrap_or_else(|| panic!("RVA {:#x} not mapped for {}", patch.rva, patch.name));
        assert_eq!(
            actual, patch.expected,
            "byte signature mismatch for {} at RVA {:#x}",
            patch.name, patch.rva
        );
    }

    let pu_bytes: &[u8] = rva_to_file(
        POST_UPDATE_EMPTY_URI_RESET.call_site_rva,
        X64_CALL_REL32_LEN,
    )
    .expect("PostUpdate call site mapped");
    assert_eq!(pu_bytes, &POST_UPDATE_EMPTY_URI_RESET.expected_call_bytes);

    for spec in &OWNER_RESET_TRAMPOLINES {
        let actual: &[u8] =
            rva_to_file(spec.call_site_rva, X64_CALL_REL32_LEN).unwrap_or_else(|| {
                panic!(
                    "call site RVA {:#x} not mapped for {}",
                    spec.call_site_rva, spec.name
                )
            });
        assert_eq!(
            actual, &spec.expected_call_bytes,
            "call signature mismatch for {}",
            spec.name
        );
    }

    let set_uri_bytes: &[u8] = rva_to_file(
        SET_URI_START_TIME_TRAMPOLINE.call_site_rva,
        X64_CALL_REL32_LEN,
    )
    .expect("SetURI call site mapped");
    assert_eq!(
        set_uri_bytes,
        &SET_URI_START_TIME_TRAMPOLINE.expected_call_bytes
    );

    let priv_uri_bytes: &[u8] = rva_to_file(
        ADD_LOBBY_ATTRIBUTE_PRIVATE_URI_TRAMPOLINE.call_site_rva,
        X64_CALL_MEM_REL32_LEN,
    )
    .expect("AddLobbyAttribute call site mapped");
    assert_eq!(
        priv_uri_bytes,
        &ADD_LOBBY_ATTRIBUTE_PRIVATE_URI_TRAMPOLINE.expected_call_bytes
    );

    let set_attr_bytes: &[u8] = rva_to_file(
        SET_LOBBY_ATTRIBUTES_MAX_LEN_TRAMPOLINE.site_rva,
        SET_LOBBY_ATTR_SITE_LEN,
    )
    .expect("SetLobbyAttributes strncpy site mapped");
    assert_eq!(
        set_attr_bytes,
        &SET_LOBBY_ATTRIBUTES_MAX_LEN_TRAMPOLINE.expected_site_bytes
    );

    let destroy_bytes: &[u8] = rva_to_file(
        ON_DESTROY_CLEAR_STARTED_TRAMPOLINE.call_site_rva,
        X64_CALL_REL32_LEN,
    )
    .expect("OnDestroySessionComplete call site mapped");
    assert_eq!(
        destroy_bytes,
        &ON_DESTROY_CLEAR_STARTED_TRAMPOLINE.expected_call_bytes
    );

    let join_bytes: &[u8] = rva_to_file(
        ON_JOIN_RESET_URI_TRAMPOLINE.call_site_rva,
        X64_CALL_REL32_LEN,
    )
    .expect("OnJoinSessionComplete call site mapped");
    assert_eq!(
        join_bytes,
        &ON_JOIN_RESET_URI_TRAMPOLINE.expected_call_bytes
    );

    let participants_bytes: &[u8] = rva_to_file(
        ON_PARTICIPANTS_KEEP_MEMBERS_TRAMPOLINE.call_site_rva,
        X64_CALL_REL32_LEN,
    )
    .expect("OnSessionParticipantsChange call site mapped");
    assert_eq!(
        participants_bytes,
        &ON_PARTICIPANTS_KEEP_MEMBERS_TRAMPOLINE.expected_call_bytes
    );
}
