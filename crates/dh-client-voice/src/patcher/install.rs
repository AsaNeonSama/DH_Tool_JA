#[cfg(windows)]
use std::ffi::c_void;

#[cfg(windows)]
use windows::Win32::System::Diagnostics::Debug::FlushInstructionCache;
#[cfg(windows)]
use windows::Win32::System::Memory::{VirtualProtect, PAGE_EXECUTE_READ, PAGE_PROTECTION_FLAGS};
#[cfg(windows)]
use windows::Win32::System::Threading::GetCurrentProcess;

#[cfg(windows)]
use crate::consts::patch::{
    DETOUR_ENGINE_LOOP_TICK, DETOUR_GET_PARTICIPANT_AUDIO_ENERGY, DETOUR_GET_WANTS_TO_TALK,
    DETOUR_IS_PARTICIPANT_SPEAKING, DETOUR_IS_PLAYER_IN_VOICE_CHAT, DETOUR_SET_WANTS_TO_TALK,
    DETOUR_SOCKET_CLOSE, DETOUR_SOCKET_RECV_FROM, DETOUR_SOCKET_SEND_TO,
    EOS_BEFORE_RECV_AUDIO_GUARD, EOS_RECV_GUARD_STUB_LEN, STANDARD_DETOUR_COUNT, TOTAL_PATCH_COUNT,
    TRAMPOLINE_ALLOC_SIZE, TRAMPOLINE_SLOT_ALIGN, X64_ABS_JMP_LEN, X64_INT3_BYTE,
    X64_JMP_REL32_LEN, X64_NOP_BYTE,
};
#[cfg(windows)]
use crate::hooks::{
    detour_engine_loop_tick, detour_get_participant_audio_energy, detour_get_wants_to_talk,
    detour_is_participant_speaking, detour_is_player_in_voice_chat, detour_set_wants_to_talk,
    detour_socket_close, detour_socket_recv_from, detour_socket_send_to, set_orig_engine_loop_tick,
    set_orig_get_participant_audio_energy, set_orig_get_wants_to_talk,
    set_orig_is_participant_speaking, set_orig_is_player_in_voice_chat, set_orig_set_wants_to_talk,
    set_orig_socket_close, set_orig_socket_recv_from, set_orig_socket_send_to, IN_DEDICATED_MATCH,
};
#[cfg(windows)]
use crate::logger::log_line;
#[cfg(windows)]
use crate::patcher::asm::{
    align_up, encode_abs_jmp_stub, encode_eos_recv_guard_stub, encode_jmp_rel32,
    encode_original_trampoline,
};
#[cfg(windows)]
use crate::patcher::memory::{allocate_nearby_rw_page, release_unused_page, write_protected_code};
#[cfg(windows)]
use crate::structs::patch::{
    DetourSpec, EosRecvGuardSpec, PatchOutcome, PatchReport, PendingSitePatch,
    StandardDetourBinding, TrampolineError, TrampolinePageBuilder,
};

/// Allocates a nearby trampoline page, switches it from `RW` to `RX`, and installs all 10 client detours.
#[cfg(windows)]
pub(crate) fn install_all_client_trampolines(
    module_base: usize,
    image_size: usize,
    report: &mut PatchReport,
) {
    let Some(page_addr): Option<usize> =
        allocate_nearby_rw_page(module_base, image_size, TRAMPOLINE_ALLOC_SIZE)
    else {
        log_line(&format!(
            "failed to allocate nearby RX trampoline page; skipping {TOTAL_PATCH_COUNT} detours"
        ));
        report.skipped += TOTAL_PATCH_COUNT;
        return;
    };

    // SAFETY: `page_addr` is a freshly committed private `PAGE_READWRITE` page of `0x1000` bytes.
    let page_slice: &mut [u8] =
        unsafe { std::slice::from_raw_parts_mut(page_addr as *mut u8, TRAMPOLINE_ALLOC_SIZE) };
    page_slice.fill(X64_INT3_BYTE);

    let mut builder: TrampolinePageBuilder<'_> = TrampolinePageBuilder {
        module_base,
        image_size,
        page_addr,
        page_slice,
        cursor: 0,
        pending_patches: Vec::with_capacity(TOTAL_PATCH_COUNT),
    };

    // 1. Zero-overhead guard on `FEOSPlusVoiceChatUser::OnVoiceChatBeforeRecvAudioRendered`.
    prepare_eos_recv_guard(
        &mut builder,
        &EOS_BEFORE_RECV_AUDIO_GUARD,
        (&raw const IN_DEDICATED_MATCH) as usize,
        report,
    );

    // 2..10. Nine standard function-entry detours with original-call trampolines.
    let standard_detours: [StandardDetourBinding; STANDARD_DETOUR_COUNT] = [
        StandardDetourBinding {
            spec: &DETOUR_SOCKET_RECV_FROM,
            handler_addr: detour_socket_recv_from as *const () as usize,
            register_orig: set_orig_socket_recv_from,
        },
        StandardDetourBinding {
            spec: &DETOUR_SOCKET_SEND_TO,
            handler_addr: detour_socket_send_to as *const () as usize,
            register_orig: set_orig_socket_send_to,
        },
        StandardDetourBinding {
            spec: &DETOUR_SOCKET_CLOSE,
            handler_addr: detour_socket_close as *const () as usize,
            register_orig: set_orig_socket_close,
        },
        StandardDetourBinding {
            spec: &DETOUR_ENGINE_LOOP_TICK,
            handler_addr: detour_engine_loop_tick as *const () as usize,
            register_orig: set_orig_engine_loop_tick,
        },
        StandardDetourBinding {
            spec: &DETOUR_SET_WANTS_TO_TALK,
            handler_addr: detour_set_wants_to_talk as *const () as usize,
            register_orig: set_orig_set_wants_to_talk,
        },
        StandardDetourBinding {
            spec: &DETOUR_GET_WANTS_TO_TALK,
            handler_addr: detour_get_wants_to_talk as *const () as usize,
            register_orig: set_orig_get_wants_to_talk,
        },
        StandardDetourBinding {
            spec: &DETOUR_IS_PARTICIPANT_SPEAKING,
            handler_addr: detour_is_participant_speaking as *const () as usize,
            register_orig: set_orig_is_participant_speaking,
        },
        StandardDetourBinding {
            spec: &DETOUR_IS_PLAYER_IN_VOICE_CHAT,
            handler_addr: detour_is_player_in_voice_chat as *const () as usize,
            register_orig: set_orig_is_player_in_voice_chat,
        },
        StandardDetourBinding {
            spec: &DETOUR_GET_PARTICIPANT_AUDIO_ENERGY,
            handler_addr: detour_get_participant_audio_energy as *const () as usize,
            register_orig: set_orig_get_participant_audio_energy,
        },
    ];

    for binding in standard_detours {
        prepare_standard_detour(&mut builder, binding, report);
    }

    let pending_patches: Vec<PendingSitePatch> = builder.pending_patches;
    if pending_patches.is_empty() {
        release_unused_page(page_addr);
        return;
    }

    // Transition the entire shared trampoline page strictly from `RW` to `RX` (zero persistent `RWX`)
    // BEFORE activating any `E9 rel32` site jumps.
    let mut old_protect: PAGE_PROTECTION_FLAGS = PAGE_PROTECTION_FLAGS(0);
    // SAFETY: Switching our populated trampoline page to `PAGE_EXECUTE_READ`.
    let protect_res: Result<(), windows::core::Error> = unsafe {
        VirtualProtect(
            page_addr as *const c_void,
            TRAMPOLINE_ALLOC_SIZE,
            PAGE_EXECUTE_READ,
            &raw mut old_protect,
        )
    };
    if protect_res.is_err() {
        log_line("VirtualProtect(PAGE_EXECUTE_READ) failed on trampoline page");
        release_unused_page(page_addr);
        report.skipped += pending_patches.len();
        return;
    }

    // SAFETY: Flushing CPU instruction cache for the executable trampoline page.
    let _flushed: Result<(), windows::core::Error> = unsafe {
        FlushInstructionCache(
            GetCurrentProcess(),
            Some(page_addr as *const c_void),
            TRAMPOLINE_ALLOC_SIZE,
        )
    };

    for patch in pending_patches {
        if let Some((orig_addr, register_orig)) = patch.register_orig {
            register_orig(orig_addr);
        }
        let outcome: PatchOutcome = write_protected_code(patch.site_addr, &patch.patch_bytes);
        log_line(&format!("detour '{}': {outcome:?}", patch.name));
        record_outcome(report, outcome);
    }
}

/// Validates and stages the zero-overhead EOS `OnVoiceChatBeforeRecvAudioRendered` guard stub.
#[cfg(windows)]
fn prepare_eos_recv_guard(
    builder: &mut TrampolinePageBuilder<'_>,
    spec: &EosRecvGuardSpec,
    flag_addr: usize,
    report: &mut PatchReport,
) {
    let stolen_len: usize = spec.expected_prologue.len();
    let Some(end_rva): Option<usize> = spec.rva.checked_add(stolen_len) else {
        record_outcome(report, PatchOutcome::OutOfBounds);
        return;
    };
    if end_rva > builder.image_size {
        record_outcome(report, PatchOutcome::OutOfBounds);
        return;
    }
    let Some(site_addr): Option<usize> = builder.module_base.checked_add(spec.rva) else {
        record_outcome(report, PatchOutcome::OutOfBounds);
        return;
    };
    let Some(resume_addr): Option<usize> = site_addr.checked_add(stolen_len) else {
        record_outcome(report, PatchOutcome::OutOfBounds);
        return;
    };

    // SAFETY: `site_addr..site_addr + stolen_len` is bounds-checked inside the mapped image.
    let current: &[u8] = unsafe { std::slice::from_raw_parts(site_addr as *const u8, stolen_len) };
    if current != spec.expected_prologue {
        log_line(&format!("detour '{}': SignatureMismatch", spec.name));
        record_outcome(report, PatchOutcome::SignatureMismatch);
        return;
    }

    let Ok(stub): Result<[u8; EOS_RECV_GUARD_STUB_LEN], TrampolineError> =
        encode_eos_recv_guard_stub(flag_addr, &spec.expected_prologue, resume_addr)
    else {
        record_outcome(report, PatchOutcome::MemoryError);
        return;
    };
    let Some(stub_addr): Option<usize> = append_stub_to_page(builder, &stub) else {
        record_outcome(report, PatchOutcome::MemoryError);
        return;
    };
    let Ok(site_jmp): Result<[u8; X64_JMP_REL32_LEN], TrampolineError> =
        encode_jmp_rel32(site_addr, stub_addr)
    else {
        record_outcome(report, PatchOutcome::MemoryError);
        return;
    };

    let mut patch_bytes: Vec<u8> = vec![X64_NOP_BYTE; stolen_len];
    patch_bytes[..X64_JMP_REL32_LEN].copy_from_slice(&site_jmp);
    builder.pending_patches.push(PendingSitePatch {
        name: spec.name,
        site_addr,
        patch_bytes,
        register_orig: None,
    });
}

/// Validates a target prologue and stages its relay stub, original-call trampoline, and `E9` jump.
#[cfg(windows)]
fn prepare_standard_detour(
    builder: &mut TrampolinePageBuilder<'_>,
    binding: StandardDetourBinding,
    report: &mut PatchReport,
) {
    let spec: &DetourSpec = binding.spec;
    let stolen_len: usize = spec.expected_prologue.len();
    let Some(end_rva): Option<usize> = spec.rva.checked_add(stolen_len) else {
        record_outcome(report, PatchOutcome::OutOfBounds);
        return;
    };
    if stolen_len < X64_JMP_REL32_LEN || end_rva > builder.image_size {
        record_outcome(report, PatchOutcome::OutOfBounds);
        return;
    }
    let Some(site_addr): Option<usize> = builder.module_base.checked_add(spec.rva) else {
        record_outcome(report, PatchOutcome::OutOfBounds);
        return;
    };
    let Some(resume_addr): Option<usize> = site_addr.checked_add(stolen_len) else {
        record_outcome(report, PatchOutcome::OutOfBounds);
        return;
    };

    // SAFETY: `site_addr..site_addr + stolen_len` is bounds-checked inside the mapped image.
    let current: &[u8] = unsafe { std::slice::from_raw_parts(site_addr as *const u8, stolen_len) };
    if current != spec.expected_prologue {
        log_line(&format!("detour '{}': SignatureMismatch", spec.name));
        record_outcome(report, PatchOutcome::SignatureMismatch);
        return;
    }

    let Ok(relay_stub): Result<[u8; X64_ABS_JMP_LEN], TrampolineError> =
        encode_abs_jmp_stub(binding.handler_addr)
    else {
        record_outcome(report, PatchOutcome::MemoryError);
        return;
    };
    let Ok(orig_stub): Result<Vec<u8>, TrampolineError> =
        encode_original_trampoline(spec.expected_prologue, resume_addr)
    else {
        record_outcome(report, PatchOutcome::MemoryError);
        return;
    };

    let Some(relay_addr): Option<usize> = append_stub_to_page(builder, &relay_stub) else {
        record_outcome(report, PatchOutcome::MemoryError);
        return;
    };
    let Some(orig_addr): Option<usize> = append_stub_to_page(builder, &orig_stub) else {
        record_outcome(report, PatchOutcome::MemoryError);
        return;
    };
    let Ok(site_jmp): Result<[u8; X64_JMP_REL32_LEN], TrampolineError> =
        encode_jmp_rel32(site_addr, relay_addr)
    else {
        record_outcome(report, PatchOutcome::MemoryError);
        return;
    };

    let mut patch_bytes: Vec<u8> = vec![X64_NOP_BYTE; stolen_len];
    patch_bytes[..X64_JMP_REL32_LEN].copy_from_slice(&site_jmp);
    builder.pending_patches.push(PendingSitePatch {
        name: spec.name,
        site_addr,
        patch_bytes,
        register_orig: Some((orig_addr, binding.register_orig)),
    });
}

/// Appends `stub` at a `16`-byte-aligned slot inside the trampoline page and returns its address.
#[cfg(windows)]
fn append_stub_to_page(builder: &mut TrampolinePageBuilder<'_>, stub: &[u8]) -> Option<usize> {
    let aligned_off: usize = align_up(builder.cursor, TRAMPOLINE_SLOT_ALIGN)?;
    let end_off: usize = aligned_off.checked_add(stub.len())?;
    if end_off > builder.page_slice.len() {
        return None;
    }
    builder.page_slice[aligned_off..end_off].copy_from_slice(stub);
    builder.cursor = end_off;
    builder.page_addr.checked_add(aligned_off)
}

/// Updates [`PatchReport`] counters for a single detour installation [`PatchOutcome`].
#[cfg(windows)]
fn record_outcome(report: &mut PatchReport, outcome: PatchOutcome) {
    match outcome {
        PatchOutcome::Applied => {
            report.applied += 1;
        }
        PatchOutcome::AlreadyApplied => {
            report.already_applied += 1;
        }
        PatchOutcome::OutOfBounds | PatchOutcome::SignatureMismatch | PatchOutcome::MemoryError => {
            report.skipped += 1;
        }
    }
}
