#[cfg(windows)]
use std::ffi::c_void;

#[cfg(windows)]
use windows::Win32::System::Diagnostics::Debug::FlushInstructionCache;
#[cfg(windows)]
use windows::Win32::System::Memory::{VirtualProtect, PAGE_EXECUTE_READ, PAGE_PROTECTION_FLAGS};
#[cfg(windows)]
use windows::Win32::System::Threading::GetCurrentProcess;

use crate::consts::patch::{
    PE_DOS_HEADER_MIN_LEN, PE_DOS_LFANEW_OFFSET, PE_DOS_SIGNATURE, PE_NT_SIGNATURE,
    PE_OPTIONAL_HDR64_MAGIC, PE_OPTIONAL_HEADER_MIN_LEN, PE_OPTIONAL_HEADER_OFFSET,
    PE_OPT_SIZE_OF_IMAGE_OFFSET, TARGET_CLIENT_EXE_NAME,
};
#[cfg(windows)]
use crate::consts::patch::{
    TRAMPOLINE_ALLOC_SIZE, TRAMPOLINE_SLOT_ALIGN, X64_ABS_JMP_LEN, X64_INT3_BYTE,
    X64_JMP_REL32_LEN, X64_NOP_BYTE,
};
#[cfg(windows)]
use crate::logger::log_line;
#[cfg(windows)]
use crate::patcher::asm::{
    align_up, encode_abs_jmp_stub, encode_jmp_rel32, encode_original_trampoline,
};
#[cfg(windows)]
use crate::patcher::memory::{allocate_nearby_rw_page, release_unused_page, write_protected_code};
#[cfg(windows)]
use crate::structs::patch::{
    BytePatchSpec, DetourBinding, DetourSpec, PatchOutcome, PatchReport, PendingSitePatch,
    TrampolineError, TrampolinePageBuilder,
};

/// Returns true when the executable basename of `process_path` matches `DreadHunger-Win64-Shipping.exe`.
#[must_use]
pub fn is_target_process_path(process_path: &str) -> bool {
    let trimmed: &str = process_path.trim();
    let basename: &str = trimmed.rsplit(['\\', '/']).next().unwrap_or(trimmed);
    basename.eq_ignore_ascii_case(TARGET_CLIENT_EXE_NAME)
}

/// Parses `OptionalHeader.SizeOfImage` from the leading PE headers of a mapped PE32+ binary.
#[must_use]
pub fn parse_pe_size_of_image(headers: &[u8]) -> Option<usize> {
    if headers.len() < PE_DOS_HEADER_MIN_LEN {
        return None;
    }
    let dos_magic: u16 = u16::from_le_bytes([headers[0], headers[1]]);
    if dos_magic != PE_DOS_SIGNATURE {
        return None;
    }
    let lfanew_end: usize = PE_DOS_LFANEW_OFFSET.checked_add(4)?;
    let lfanew_bytes: [u8; 4] = headers
        .get(PE_DOS_LFANEW_OFFSET..lfanew_end)?
        .try_into()
        .ok()?;
    let pe_offset: usize = usize::try_from(u32::from_le_bytes(lfanew_bytes)).ok()?;

    let nt_sig_end: usize = pe_offset.checked_add(4)?;
    let nt_sig_bytes: [u8; 4] = headers.get(pe_offset..nt_sig_end)?.try_into().ok()?;
    if u32::from_le_bytes(nt_sig_bytes) != PE_NT_SIGNATURE {
        return None;
    }

    let opt_offset: usize = pe_offset.checked_add(PE_OPTIONAL_HEADER_OFFSET)?;
    if opt_offset.checked_add(PE_OPTIONAL_HEADER_MIN_LEN)? > headers.len() {
        return None;
    }
    let opt_magic_end: usize = opt_offset.checked_add(2)?;
    let opt_magic_bytes: [u8; 2] = headers.get(opt_offset..opt_magic_end)?.try_into().ok()?;
    if u16::from_le_bytes(opt_magic_bytes) != PE_OPTIONAL_HDR64_MAGIC {
        return None;
    }

    let size_offset: usize = opt_offset.checked_add(PE_OPT_SIZE_OF_IMAGE_OFFSET)?;
    let size_end: usize = size_offset.checked_add(4)?;
    let size_bytes: [u8; 4] = headers.get(size_offset..size_end)?.try_into().ok()?;
    let image_size: usize = usize::try_from(u32::from_le_bytes(size_bytes)).ok()?;
    (image_size > PE_DOS_HEADER_MIN_LEN).then_some(image_size)
}

/// Verifies that `expected` bytes appear verbatim at `module_base + rva` within `image_size`.
#[must_use]
pub fn verify_image_signature(
    module_base: usize,
    image_size: usize,
    rva: usize,
    expected: &[u8],
) -> bool {
    if module_base == 0 || expected.is_empty() {
        return false;
    }
    let Some(end_rva): Option<usize> = rva.checked_add(expected.len()) else {
        return false;
    };
    if end_rva > image_size {
        return false;
    }
    let Some(addr): Option<usize> = module_base.checked_add(rva) else {
        return false;
    };
    // SAFETY: `addr..addr + expected.len()` is bounds-checked inside the mapped PE image.
    let actual: &[u8] = unsafe { std::slice::from_raw_parts(addr as *const u8, expected.len()) };
    actual == expected
}

/// Allocates a single nearby `RW -> RX` trampoline page and installs all specified function detours.
#[cfg(windows)]
pub(crate) fn install_console_detours(
    module_base: usize,
    image_size: usize,
    bindings: &[DetourBinding],
    report: &mut PatchReport,
) {
    if bindings.is_empty() {
        return;
    }

    let Some(page_addr): Option<usize> =
        allocate_nearby_rw_page(module_base, image_size, TRAMPOLINE_ALLOC_SIZE)
    else {
        log_line("failed to allocate nearby RX trampoline page");
        report.skipped += bindings.len();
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
        pending_patches: Vec::with_capacity(bindings.len()),
    };

    for binding in bindings {
        prepare_detour(
            &mut builder,
            binding.spec,
            binding.handler_addr,
            binding.register_orig,
            report,
        );
    }

    let pending_patches: Vec<PendingSitePatch> = builder.pending_patches;
    if pending_patches.is_empty() {
        release_unused_page(page_addr);
        return;
    }

    let mut old_protect: PAGE_PROTECTION_FLAGS = PAGE_PROTECTION_FLAGS(0);
    // SAFETY: Switching the populated trampoline page strictly from `RW` to `RX` (zero persistent `RWX`).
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

    // SAFETY: Flushing CPU instruction cache for the newly executable trampoline page.
    let _flushed: Result<(), windows::core::Error> = unsafe {
        FlushInstructionCache(
            GetCurrentProcess(),
            Some(page_addr as *const c_void),
            TRAMPOLINE_ALLOC_SIZE,
        )
    };

    for patch in pending_patches {
        (patch.register_orig)(patch.orig_addr);
        let outcome: PatchOutcome = write_protected_code(patch.site_addr, &patch.patch_bytes);
        log_line(&format!("detour '{}': {outcome:?}", patch.name));
        record_outcome(report, outcome);
    }
}

/// Validates expected bytes at `spec.rva` and applies an in-place machine-code patch.
#[cfg(windows)]
pub(crate) fn apply_byte_patch(
    module_base: usize,
    image_size: usize,
    spec: &BytePatchSpec,
    report: &mut PatchReport,
) {
    let patch_len: usize = spec.expected.len();
    if patch_len == 0 || patch_len != spec.replacement.len() {
        record_outcome(report, PatchOutcome::OutOfBounds);
        return;
    }
    let Some(end_rva): Option<usize> = spec.rva.checked_add(patch_len) else {
        record_outcome(report, PatchOutcome::OutOfBounds);
        return;
    };
    if end_rva > image_size {
        record_outcome(report, PatchOutcome::OutOfBounds);
        return;
    }
    let Some(site_addr): Option<usize> = module_base.checked_add(spec.rva) else {
        record_outcome(report, PatchOutcome::OutOfBounds);
        return;
    };

    // SAFETY: `site_addr..site_addr + patch_len` is bounds-checked inside the mapped PE image.
    let current: &[u8] = unsafe { std::slice::from_raw_parts(site_addr as *const u8, patch_len) };
    if current == spec.replacement {
        log_line(&format!("byte patch '{}': AlreadyApplied", spec.name));
        record_outcome(report, PatchOutcome::AlreadyApplied);
        return;
    }
    if current != spec.expected {
        log_line(&format!("byte patch '{}': SignatureMismatch", spec.name));
        record_outcome(report, PatchOutcome::SignatureMismatch);
        return;
    }

    let outcome: PatchOutcome = write_protected_code(site_addr, spec.replacement);
    log_line(&format!("byte patch '{}': {outcome:?}", spec.name));
    record_outcome(report, outcome);
}

/// Validates target prologue bytes and populates relay + original-call stubs inside `builder`.
#[cfg(windows)]
fn prepare_detour(
    builder: &mut TrampolinePageBuilder<'_>,
    spec: &DetourSpec,
    handler_addr: usize,
    register_orig: fn(usize),
    report: &mut PatchReport,
) {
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
        encode_abs_jmp_stub(handler_addr)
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
        orig_addr,
        register_orig,
    });
}

/// Appends `stub` at a `16`-byte-aligned offset inside the trampoline page and returns its address.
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
