#[cfg(windows)]
use std::ffi::c_void;

#[cfg(all(windows, feature = "private-uri"))]
use crate::consts::patch::ADD_LOBBY_ATTRIBUTE_PRIVATE_URI_TRAMPOLINE;
#[cfg(windows)]
use crate::consts::patch::{
    DEFAULT_ALLOC_GRANULARITY, DIRECT_PATCHES, ON_DESTROY_CLEAR_STARTED_TRAMPOLINE,
    ON_JOIN_RESET_URI_TRAMPOLINE, ON_PARTICIPANTS_KEEP_MEMBERS_TRAMPOLINE, OWNER_RESET_TRAMPOLINES,
    PAGE_PROTECTION_BASE_MASK, POST_UPDATE_EMPTY_URI_RESET,
    SET_LOBBY_ATTRIBUTES_MAX_LEN_TRAMPOLINE, SET_LOBBY_ATTR_SITE_LEN,
    SET_URI_START_TIME_TRAMPOLINE, TOTAL_PATCH_COUNT, TRAMPOLINE_ALLOC_SIZE,
    TRAMPOLINE_MAX_DISTANCE, X64_CALL_REL32_LEN, X64_INT3_BYTE, X64_NOP_BYTE,
};
#[cfg(all(windows, feature = "private-uri"))]
use crate::patcher::asm::encode_add_lobby_attribute_private_uri_trampoline;
#[cfg(windows)]
use crate::patcher::asm::{
    encode_call_rel32, encode_on_destroy_clear_started_trampoline,
    encode_on_join_reset_uri_trampoline, encode_on_participants_keep_members_trampoline,
    encode_owner_reset_trampoline, encode_post_update_empty_uri_trampoline,
    encode_set_lobby_attributes_max_len_trampoline, encode_set_uri_start_time_trampoline,
};
#[cfg(windows)]
use crate::patcher::verify::{
    align_down, align_up, is_target_process_path, parse_pe_size_of_image, record_outcome,
    resolve_checked_image_range, resolve_checked_image_rva,
};
#[cfg(all(windows, feature = "private-uri"))]
use crate::structs::patch::AddLobbyAttributePrivateUriSpec;
use crate::structs::patch::PatchReport;
#[cfg(windows)]
use crate::structs::patch::{
    BytePatch, OnDestroyClearStartedSpec, OnJoinResetUriSpec, OnParticipantsKeepMembersSpec,
    OwnedVirtualPage, OwnerResetTrampolineSpec, PatchOutcome, PostUpdateUriResetSpec,
    SetLobbyAttributesMaxLenSpec, SetUriStartTimeTrampolineSpec, TrampolineError,
    VirtualProtectGuard,
};

#[cfg(windows)]
use windows::core::PCWSTR;
#[cfg(windows)]
use windows::Win32::Foundation::HMODULE;
#[cfg(windows)]
use windows::Win32::System::Diagnostics::Debug::FlushInstructionCache;
#[cfg(windows)]
use windows::Win32::System::LibraryLoader::{GetModuleFileNameW, GetModuleHandleW};
#[cfg(windows)]
use windows::Win32::System::Memory::{
    VirtualAlloc, VirtualFree, VirtualProtect, VirtualQuery, MEMORY_BASIC_INFORMATION, MEM_COMMIT,
    MEM_FREE, MEM_RELEASE, MEM_RESERVE, PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE,
    PAGE_EXECUTE_WRITECOPY, PAGE_GUARD, PAGE_NOACCESS, PAGE_PROTECTION_FLAGS, PAGE_READONLY,
    PAGE_READWRITE, PAGE_WRITECOPY,
};
#[cfg(windows)]
use windows::Win32::System::SystemInformation::{GetSystemInfo, SYSTEM_INFO};
#[cfg(windows)]
use windows::Win32::System::Threading::GetCurrentProcess;

#[cfg(windows)]
impl OwnedVirtualPage {
    /// Allocates a private `PAGE_READWRITE` page via `VirtualAlloc`.
    #[must_use]
    pub fn allocate_private_rw(size: usize) -> Option<Self> {
        if size == 0 {
            return None;
        }
        // SAFETY: Requesting a fresh private `PAGE_READWRITE` allocation of `size` bytes.
        let ptr: *mut c_void =
            unsafe { VirtualAlloc(None, size, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE) };
        if ptr.is_null() {
            None
        } else {
            Some(Self { addr: ptr as usize })
        }
    }

    /// Allocates a `PAGE_READWRITE` page within `±TRAMPOLINE_MAX_DISTANCE` of `module_base`.
    #[must_use]
    pub fn allocate_nearby_rw(module_base: usize, image_size: usize, size: usize) -> Option<Self> {
        let addr: usize = allocate_nearby_rw_page(module_base, image_size, size)?;
        Some(Self { addr })
    }

    /// Returns the base address of the owned virtual allocation.
    #[must_use]
    pub const fn addr(&self) -> usize {
        self.addr
    }

    /// Transfers ownership of the allocation to permanent process lifetime so `Drop` does not
    /// release it.
    #[must_use]
    pub fn defuse(mut self) -> usize {
        let raw: usize = self.addr;
        self.addr = 0;
        raw
    }
}

#[cfg(windows)]
impl Drop for OwnedVirtualPage {
    /// Releases the owned virtual page unless ownership was transferred via `defuse`.
    fn drop(&mut self) {
        if self.addr != 0 {
            // SAFETY: `self.addr` is an unreleased `VirtualAlloc` base pointer owned exclusively
            // by this guard.
            let _freed: Result<(), windows::core::Error> =
                unsafe { VirtualFree(self.addr as *mut c_void, 0, MEM_RELEASE) };
            self.addr = 0;
        }
    }
}

#[cfg(windows)]
impl VirtualProtectGuard {
    /// Changes page protection of `[addr, addr + len)` to `new_protect`, returning an RAII guard
    /// that restores the prior protection flags upon drop or explicit `restore()`.
    ///
    /// # Safety
    ///
    /// `addr..addr + len` must refer to a valid committed memory range whose temporary protection
    /// change will not violate invariants of concurrent threads.
    #[must_use]
    pub unsafe fn acquire(
        addr: usize,
        len: usize,
        new_protect: PAGE_PROTECTION_FLAGS,
    ) -> Option<Self> {
        if addr == 0 || len == 0 || addr.checked_add(len).is_none() {
            return None;
        }
        let mut old_protect: PAGE_PROTECTION_FLAGS = PAGE_PROTECTION_FLAGS(0);
        // SAFETY: Caller guarantees `[addr, addr + len)` is a valid committed memory range.
        let protect_res: Result<(), windows::core::Error> = unsafe {
            VirtualProtect(
                addr as *const c_void,
                len,
                new_protect,
                &raw mut old_protect,
            )
        };
        if protect_res.is_err() {
            return None;
        }
        Some(Self {
            addr,
            len,
            old_protect,
            active: true,
        })
    }

    /// Returns the previous page protection flags recorded when acquiring this guard.
    #[must_use]
    pub const fn old_protect(&self) -> PAGE_PROTECTION_FLAGS {
        self.old_protect
    }

    /// Explicitly restores the original page protection flags, returning whether Win32 succeeded.
    #[must_use]
    pub fn restore(mut self) -> bool {
        self.restore_inner()
    }

    /// Restores the saved page protection once and marks the guard inactive.
    fn restore_inner(&mut self) -> bool {
        if !self.active {
            return true;
        }
        self.active = false;
        let mut ignored_protect: PAGE_PROTECTION_FLAGS = PAGE_PROTECTION_FLAGS(0);
        // SAFETY: Restoring the original protection of `[self.addr, self.addr + self.len)` that
        // was successfully altered by `acquire()`.
        unsafe {
            VirtualProtect(
                self.addr as *const c_void,
                self.len,
                self.old_protect,
                &raw mut ignored_protect,
            )
        }
        .is_ok()
    }
}

#[cfg(windows)]
impl Drop for VirtualProtectGuard {
    /// Ensures original page protection is restored on scope exit or panic unwind.
    fn drop(&mut self) {
        let _restored: bool = self.restore_inner();
    }
}

/// Applies all patches to the current process if and only if it is `DreadHunger-Win64-Shipping.exe`.
#[cfg(windows)]
#[must_use]
pub fn apply_client_patches_if_target() -> PatchReport {
    let Some(exe_path): Option<String> = current_process_exe_path() else {
        return PatchReport {
            target_matched: false,
            applied: 0,
            already_applied: 0,
            skipped: 0,
        };
    };

    if !is_target_process_path(&exe_path) {
        return PatchReport {
            target_matched: false,
            applied: 0,
            already_applied: 0,
            skipped: 0,
        };
    }

    // SAFETY: Passing `None` to `GetModuleHandleW` returns the already-loaded base HMODULE
    // of the current process image without acquiring or mutating loader locks.
    let Ok(module_handle): Result<HMODULE, windows::core::Error> =
        (unsafe { GetModuleHandleW(PCWSTR::null()) })
    else {
        return PatchReport {
            target_matched: true,
            applied: 0,
            already_applied: 0,
            skipped: TOTAL_PATCH_COUNT,
        };
    };

    let module_base: usize = module_handle.0 as usize;
    let Some(image_size): Option<usize> = read_live_image_size(module_base) else {
        return PatchReport {
            target_matched: true,
            applied: 0,
            already_applied: 0,
            skipped: TOTAL_PATCH_COUNT,
        };
    };

    let mut report: PatchReport = PatchReport {
        target_matched: true,
        applied: 0,
        already_applied: 0,
        skipped: 0,
    };

    for patch in &DIRECT_PATCHES {
        let outcome: PatchOutcome = apply_live_direct_patch(module_base, image_size, patch);
        record_outcome(&mut report, outcome);
    }

    let post_update_outcome: PatchOutcome =
        apply_live_post_update_trampoline(module_base, image_size, &POST_UPDATE_EMPTY_URI_RESET);
    record_outcome(&mut report, post_update_outcome);

    for owner_spec in &OWNER_RESET_TRAMPOLINES {
        let owner_outcome: PatchOutcome =
            apply_live_owner_reset_trampoline(module_base, image_size, owner_spec);
        record_outcome(&mut report, owner_outcome);
    }

    let set_uri_start_time_outcome: PatchOutcome = apply_live_set_uri_start_time_trampoline(
        module_base,
        image_size,
        &SET_URI_START_TIME_TRAMPOLINE,
    );
    record_outcome(&mut report, set_uri_start_time_outcome);

    apply_reconnect_trampolines(module_base, image_size, &mut report);

    #[cfg(feature = "private-uri")]
    {
        let private_uri_outcome: PatchOutcome =
            apply_live_add_lobby_attribute_private_uri_trampoline(
                module_base,
                image_size,
                &ADD_LOBBY_ATTRIBUTE_PRIVATE_URI_TRAMPOLINE,
            );
        record_outcome(&mut report, private_uri_outcome);
    }

    report
}

/// Non-Windows stub returning an empty report.
#[cfg(not(windows))]
#[must_use]
pub fn apply_client_patches_if_target() -> PatchReport {
    PatchReport {
        target_matched: false,
        applied: 0,
        already_applied: 0,
        skipped: 0,
    }
}

/// Applies the four reconnect and session-hygiene trampoline patches.
#[cfg(windows)]
fn apply_reconnect_trampolines(module_base: usize, image_size: usize, report: &mut PatchReport) {
    let members_max_len_outcome: PatchOutcome = apply_live_set_lobby_attributes_max_len_trampoline(
        module_base,
        image_size,
        &SET_LOBBY_ATTRIBUTES_MAX_LEN_TRAMPOLINE,
    );
    record_outcome(report, members_max_len_outcome);

    let destroy_clear_outcome: PatchOutcome = apply_live_on_destroy_clear_started_trampoline(
        module_base,
        image_size,
        &ON_DESTROY_CLEAR_STARTED_TRAMPOLINE,
    );
    record_outcome(report, destroy_clear_outcome);

    let join_reset_outcome: PatchOutcome = apply_live_on_join_reset_uri_trampoline(
        module_base,
        image_size,
        &ON_JOIN_RESET_URI_TRAMPOLINE,
    );
    record_outcome(report, join_reset_outcome);

    let participants_keep_outcome: PatchOutcome =
        apply_live_on_participants_keep_members_trampoline(
            module_base,
            image_size,
            &ON_PARTICIPANTS_KEEP_MEMBERS_TRAMPOLINE,
        );
    record_outcome(report, participants_keep_outcome);
}

/// Queries the full executable path of the current process via `GetModuleFileNameW`.
#[cfg(windows)]
fn current_process_exe_path() -> Option<String> {
    let mut capacity: usize = crate::consts::proxy::WIN32_PATH_BUF_CAPACITY;
    while capacity <= crate::consts::proxy::WIN32_PATH_BUF_MAX {
        let mut buf: Vec<u16> = vec![0u16; capacity];
        // SAFETY: `buf` is a writable UTF-16 buffer of length `capacity`, and passing `None`
        // queries the path of the current process image.
        let written: u32 = unsafe { GetModuleFileNameW(None, &mut buf) };
        if written == 0 {
            return None;
        }
        let written_usize: usize = usize::try_from(written).ok()?;
        if written_usize < capacity {
            return Some(String::from_utf16_lossy(&buf[..written_usize]));
        }
        capacity = capacity.checked_mul(2)?;
    }
    None
}

/// Returns whether a Win32 page protection value permits safe memory reads.
#[cfg(windows)]
fn is_protection_readable(protect: PAGE_PROTECTION_FLAGS) -> bool {
    if (protect.0 & PAGE_GUARD.0) != 0 || (protect.0 & PAGE_NOACCESS.0) != 0 {
        return false;
    }
    let base_prot: u32 = protect.0 & PAGE_PROTECTION_BASE_MASK;
    base_prot == PAGE_READONLY.0
        || base_prot == PAGE_READWRITE.0
        || base_prot == PAGE_WRITECOPY.0
        || base_prot == PAGE_EXECUTE_READ.0
        || base_prot == PAGE_EXECUTE_READWRITE.0
        || base_prot == PAGE_EXECUTE_WRITECOPY.0
}

/// Verifies via `VirtualQuery` that `[addr, addr + len)` is committed and readable.
#[cfg(windows)]
fn is_readable_memory_range(addr: usize, len: usize) -> bool {
    let Some(end_addr): Option<usize> = addr.checked_add(len) else {
        return false;
    };
    if addr == 0 || len == 0 {
        return false;
    }
    let mut cursor: usize = addr;
    while cursor < end_addr {
        let mut mbi: MEMORY_BASIC_INFORMATION = MEMORY_BASIC_INFORMATION::default();
        // SAFETY: `VirtualQuery` performs a read-only query of the virtual address layout.
        let queried: usize = unsafe {
            VirtualQuery(
                Some(cursor as *const c_void),
                &raw mut mbi,
                std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
            )
        };
        if queried == 0 || mbi.State != MEM_COMMIT || !is_protection_readable(mbi.Protect) {
            return false;
        }
        let region_base: usize = mbi.BaseAddress as usize;
        let Some(region_end): Option<usize> = region_base.checked_add(mbi.RegionSize) else {
            return false;
        };
        if region_end <= cursor {
            return false;
        }
        cursor = region_end.min(end_addr);
    }
    true
}

/// Reads and parses `SizeOfImage` from the mapped PE32+ header at `module_base`.
#[cfg(windows)]
fn read_live_image_size(module_base: usize) -> Option<usize> {
    if !is_readable_memory_range(module_base, TRAMPOLINE_ALLOC_SIZE) {
        return None;
    }
    // SAFETY: `is_readable_memory_range` verified that `[module_base, module_base + 0x1000)` is
    // committed and readable inside the running process.
    let header_slice: &[u8] =
        unsafe { std::slice::from_raw_parts(module_base as *const u8, TRAMPOLINE_ALLOC_SIZE) };
    parse_pe_size_of_image(header_slice)
}

/// Verifies bounds and signature, then applies a single direct byte patch in live memory.
#[cfg(windows)]
fn apply_live_direct_patch(
    module_base: usize,
    image_size: usize,
    patch: &BytePatch,
) -> PatchOutcome {
    if patch.expected.is_empty() || patch.expected.len() != patch.replacement.len() {
        return PatchOutcome::SignatureMismatch;
    }
    let Some(target_addr): Option<usize> =
        resolve_checked_image_range(module_base, image_size, patch.rva, patch.expected.len())
    else {
        return PatchOutcome::OutOfBounds;
    };
    if !is_readable_memory_range(target_addr, patch.expected.len()) {
        return PatchOutcome::MemoryError;
    }

    // SAFETY: `target_addr..target_addr + expected.len()` is bounds-checked inside the mapped
    // image and confirmed committed + readable by `is_readable_memory_range`.
    let current_bytes: &[u8] =
        unsafe { std::slice::from_raw_parts(target_addr as *const u8, patch.expected.len()) };
    if current_bytes == patch.replacement {
        return PatchOutcome::AlreadyApplied;
    }
    if current_bytes != patch.expected {
        return PatchOutcome::SignatureMismatch;
    }

    write_protected_code(target_addr, patch.replacement)
}

/// Verifies image bounds, readability, and exact signature bytes for a live trampoline site.
#[cfg(windows)]
fn verify_live_site_signature(
    module_base: usize,
    image_size: usize,
    site_rva: usize,
    expected_site_bytes: &[u8],
) -> Result<usize, PatchOutcome> {
    let Some(site_addr): Option<usize> =
        resolve_checked_image_range(module_base, image_size, site_rva, expected_site_bytes.len())
    else {
        return Err(PatchOutcome::OutOfBounds);
    };
    if !is_readable_memory_range(site_addr, expected_site_bytes.len()) {
        return Err(PatchOutcome::MemoryError);
    }

    // SAFETY: `site_addr..site_addr + expected_site_bytes.len()` is bounds-checked inside the
    // mapped image and confirmed committed + readable by `is_readable_memory_range`.
    let current_site: &[u8] =
        unsafe { std::slice::from_raw_parts(site_addr as *const u8, expected_site_bytes.len()) };
    if current_site != expected_site_bytes {
        return Err(PatchOutcome::SignatureMismatch);
    }
    Ok(site_addr)
}

/// Allocates a nearby RX page, encodes the trampoline stub, and patches an already-verified site.
#[cfg(windows)]
fn install_verified_trampoline<const STUB_LEN: usize, F>(
    module_base: usize,
    image_size: usize,
    site_addr: usize,
    site_len: usize,
    encode_stub: F,
) -> PatchOutcome
where
    F: FnOnce(usize) -> Result<[u8; STUB_LEN], TrampolineError>,
{
    let Some(trampoline_page): Option<OwnedVirtualPage> =
        OwnedVirtualPage::allocate_nearby_rw(module_base, image_size, TRAMPOLINE_ALLOC_SIZE)
    else {
        return PatchOutcome::MemoryError;
    };

    let Ok(stub_bytes): Result<[u8; STUB_LEN], TrampolineError> =
        encode_stub(trampoline_page.addr())
    else {
        return PatchOutcome::MemoryError;
    };

    install_rx_trampoline_and_patch_site(site_addr, trampoline_page, &stub_bytes, site_len)
}

/// Verifies a call site and installs a nearby RX trampoline stub in one step.
#[cfg(windows)]
fn apply_live_trampoline<const STUB_LEN: usize, F>(
    module_base: usize,
    image_size: usize,
    site_rva: usize,
    expected_site_bytes: &[u8],
    encode_stub: F,
) -> PatchOutcome
where
    F: FnOnce(usize) -> Result<[u8; STUB_LEN], TrampolineError>,
{
    let site_addr: usize =
        match verify_live_site_signature(module_base, image_size, site_rva, expected_site_bytes) {
            Ok(addr) => addr,
            Err(outcome) => return outcome,
        };

    install_verified_trampoline(
        module_base,
        image_size,
        site_addr,
        expected_site_bytes.len(),
        encode_stub,
    )
}

/// Installs the `PostUpdate` empty-URI `ResetURI` trampoline.
#[cfg(windows)]
fn apply_live_post_update_trampoline(
    module_base: usize,
    image_size: usize,
    spec: &PostUpdateUriResetSpec,
) -> PatchOutcome {
    let Some(original_get_addr): Option<usize> =
        resolve_checked_image_rva(module_base, image_size, spec.original_get_rva)
    else {
        return PatchOutcome::OutOfBounds;
    };
    let Some(get_gi_addr): Option<usize> =
        resolve_checked_image_rva(module_base, image_size, spec.get_game_instance_rva)
    else {
        return PatchOutcome::OutOfBounds;
    };
    let Some(reset_uri_addr): Option<usize> =
        resolve_checked_image_rva(module_base, image_size, spec.reset_uri_rva)
    else {
        return PatchOutcome::OutOfBounds;
    };

    apply_live_trampoline(
        module_base,
        image_size,
        spec.call_site_rva,
        &spec.expected_call_bytes,
        |trampoline_addr: usize| {
            encode_post_update_empty_uri_trampoline(
                trampoline_addr,
                original_get_addr,
                get_gi_addr,
                reset_uri_addr,
            )
        },
    )
}

/// Installs an owner-gated `ResetURI` and `bHasGameStarted` reset trampoline.
#[cfg(windows)]
fn apply_live_owner_reset_trampoline(
    module_base: usize,
    image_size: usize,
    spec: &OwnerResetTrampolineSpec,
) -> PatchOutcome {
    let Some(is_owner_addr): Option<usize> =
        resolve_checked_image_rva(module_base, image_size, spec.is_session_owner_rva)
    else {
        return PatchOutcome::OutOfBounds;
    };
    let Some(get_gi_addr): Option<usize> =
        resolve_checked_image_rva(module_base, image_size, spec.get_game_instance_rva)
    else {
        return PatchOutcome::OutOfBounds;
    };
    let Some(reset_uri_addr): Option<usize> =
        resolve_checked_image_rva(module_base, image_size, spec.reset_uri_rva)
    else {
        return PatchOutcome::OutOfBounds;
    };

    apply_live_trampoline(
        module_base,
        image_size,
        spec.call_site_rva,
        &spec.expected_call_bytes,
        |trampoline_addr: usize| {
            encode_owner_reset_trampoline(
                trampoline_addr,
                is_owner_addr,
                get_gi_addr,
                reset_uri_addr,
            )
        },
    )
}

/// Installs the `SetURI` `StartUTCDateTime` stamping trampoline.
#[cfg(windows)]
fn apply_live_set_uri_start_time_trampoline(
    module_base: usize,
    image_size: usize,
    spec: &SetUriStartTimeTrampolineSpec,
) -> PatchOutcome {
    let Some(utc_now_addr): Option<usize> =
        resolve_checked_image_rva(module_base, image_size, spec.utc_now_rva)
    else {
        return PatchOutcome::OutOfBounds;
    };
    let Some(update_session_addr): Option<usize> =
        resolve_checked_image_rva(module_base, image_size, spec.update_session_rva)
    else {
        return PatchOutcome::OutOfBounds;
    };

    apply_live_trampoline(
        module_base,
        image_size,
        spec.call_site_rva,
        &spec.expected_call_bytes,
        |trampoline_addr: usize| {
            encode_set_uri_start_time_trampoline(trampoline_addr, utc_now_addr, update_session_addr)
        },
    )
}

/// Installs the Plan B `AddLobbyAttribute` private-`URI` visibility trampoline.
#[cfg(all(windows, feature = "private-uri"))]
fn apply_live_add_lobby_attribute_private_uri_trampoline(
    module_base: usize,
    image_size: usize,
    spec: &AddLobbyAttributePrivateUriSpec,
) -> PatchOutcome {
    let Some(iat_slot_addr): Option<usize> = resolve_checked_image_range(
        module_base,
        image_size,
        spec.iat_slot_rva,
        std::mem::size_of::<usize>(),
    ) else {
        return PatchOutcome::OutOfBounds;
    };

    apply_live_trampoline(
        module_base,
        image_size,
        spec.call_site_rva,
        &spec.expected_call_bytes,
        |trampoline_addr: usize| {
            encode_add_lobby_attribute_private_uri_trampoline(trampoline_addr, iat_slot_addr)
        },
    )
}

/// Installs the `SetLobbyAttributes` 1000-byte UTF-8 safe copy trampoline with a dedicated RW page.
#[cfg(windows)]
fn apply_live_set_lobby_attributes_max_len_trampoline(
    module_base: usize,
    image_size: usize,
    spec: &SetLobbyAttributesMaxLenSpec,
) -> PatchOutcome {
    let site_addr: usize = match verify_live_site_signature(
        module_base,
        image_size,
        spec.site_rva,
        &spec.expected_site_bytes,
    ) {
        Ok(addr) => addr,
        Err(outcome) => return outcome,
    };

    let Some(rw_buffer_page): Option<OwnedVirtualPage> =
        OwnedVirtualPage::allocate_private_rw(TRAMPOLINE_ALLOC_SIZE)
    else {
        return PatchOutcome::MemoryError;
    };
    let rw_buffer_addr: usize = rw_buffer_page.addr();

    let outcome: PatchOutcome = install_verified_trampoline(
        module_base,
        image_size,
        site_addr,
        SET_LOBBY_ATTR_SITE_LEN,
        |_trampoline_addr: usize| encode_set_lobby_attributes_max_len_trampoline(rw_buffer_addr),
    );
    if outcome == PatchOutcome::Applied {
        let _leaked_rw: usize = rw_buffer_page.defuse();
    }
    outcome
}

/// Installs the `OnDestroySessionComplete` `bHasGameStarted` clear trampoline.
#[cfg(windows)]
fn apply_live_on_destroy_clear_started_trampoline(
    module_base: usize,
    image_size: usize,
    spec: &OnDestroyClearStartedSpec,
) -> PatchOutcome {
    let Some(callee_addr): Option<usize> =
        resolve_checked_image_rva(module_base, image_size, spec.original_callee_rva)
    else {
        return PatchOutcome::OutOfBounds;
    };

    apply_live_trampoline(
        module_base,
        image_size,
        spec.call_site_rva,
        &spec.expected_call_bytes,
        |trampoline_addr: usize| {
            encode_on_destroy_clear_started_trampoline(trampoline_addr, callee_addr)
        },
    )
}

/// Installs the `OnJoinSessionComplete` `ResetURI` trampoline.
#[cfg(windows)]
fn apply_live_on_join_reset_uri_trampoline(
    module_base: usize,
    image_size: usize,
    spec: &OnJoinResetUriSpec,
) -> PatchOutcome {
    let Some(get_gi_addr): Option<usize> =
        resolve_checked_image_rva(module_base, image_size, spec.get_game_instance_rva)
    else {
        return PatchOutcome::OutOfBounds;
    };
    let Some(reset_uri_addr): Option<usize> =
        resolve_checked_image_rva(module_base, image_size, spec.reset_uri_rva)
    else {
        return PatchOutcome::OutOfBounds;
    };
    let Some(update_addr): Option<usize> =
        resolve_checked_image_rva(module_base, image_size, spec.update_session_rva)
    else {
        return PatchOutcome::OutOfBounds;
    };

    apply_live_trampoline(
        module_base,
        image_size,
        spec.call_site_rva,
        &spec.expected_call_bytes,
        |trampoline_addr: usize| {
            encode_on_join_reset_uri_trampoline(
                trampoline_addr,
                get_gi_addr,
                reset_uri_addr,
                update_addr,
            )
        },
    )
}

/// Installs the `OnSessionParticipantsChange` `IsLobbyMap` guard trampoline.
#[cfg(windows)]
fn apply_live_on_participants_keep_members_trampoline(
    module_base: usize,
    image_size: usize,
    spec: &OnParticipantsKeepMembersSpec,
) -> PatchOutcome {
    let Some(is_lobby_map_addr): Option<usize> =
        resolve_checked_image_rva(module_base, image_size, spec.is_lobby_map_rva)
    else {
        return PatchOutcome::OutOfBounds;
    };

    apply_live_trampoline(
        module_base,
        image_size,
        spec.call_site_rva,
        &spec.expected_call_bytes,
        |trampoline_addr: usize| {
            encode_on_participants_keep_members_trampoline(trampoline_addr, is_lobby_map_addr)
        },
    )
}

/// Writes a trampoline stub into an RX page, flushes icache, and patches the target call site.
#[cfg(windows)]
fn install_rx_trampoline_and_patch_site(
    call_site_addr: usize,
    trampoline_page: OwnedVirtualPage,
    stub_bytes: &[u8],
    site_len: usize,
) -> PatchOutcome {
    let trampoline_addr: usize = trampoline_page.addr();
    if stub_bytes.len() > TRAMPOLINE_ALLOC_SIZE
        || !(X64_CALL_REL32_LEN..=SET_LOBBY_ATTR_SITE_LEN).contains(&site_len)
    {
        return PatchOutcome::MemoryError;
    }

    let Ok(patched_call): Result<[u8; X64_CALL_REL32_LEN], TrampolineError> =
        encode_call_rel32(call_site_addr, trampoline_addr)
    else {
        return PatchOutcome::MemoryError;
    };

    // SAFETY: `trampoline_addr` was freshly committed as `PAGE_READWRITE` with size
    // `TRAMPOLINE_ALLOC_SIZE` (`>= stub_bytes.len()`).
    unsafe {
        let page_slice: &mut [u8] =
            std::slice::from_raw_parts_mut(trampoline_addr as *mut u8, TRAMPOLINE_ALLOC_SIZE);
        page_slice.fill(X64_INT3_BYTE);
        page_slice[..stub_bytes.len()].copy_from_slice(stub_bytes);
    }

    let mut old_protect: PAGE_PROTECTION_FLAGS = PAGE_PROTECTION_FLAGS(0);
    // SAFETY: Switching our newly written trampoline page from `RW` to `RX` (no persistent `RWX`)
    // before redirecting execution to it.
    let protect_result: Result<(), windows::core::Error> = unsafe {
        VirtualProtect(
            trampoline_addr as *const c_void,
            TRAMPOLINE_ALLOC_SIZE,
            PAGE_EXECUTE_READ,
            &raw mut old_protect,
        )
    };
    if protect_result.is_err() {
        return PatchOutcome::MemoryError;
    }

    // SAFETY: Flush CPU instruction cache for the freshly written executable trampoline page.
    let _flushed: Result<(), windows::core::Error> = unsafe {
        FlushInstructionCache(
            GetCurrentProcess(),
            Some(trampoline_addr as *const c_void),
            TRAMPOLINE_ALLOC_SIZE,
        )
    };

    let mut patched_site: [u8; SET_LOBBY_ATTR_SITE_LEN] = [X64_NOP_BYTE; SET_LOBBY_ATTR_SITE_LEN];
    patched_site[..X64_CALL_REL32_LEN].copy_from_slice(&patched_call);
    let outcome: PatchOutcome = write_protected_code(call_site_addr, &patched_site[..site_len]);
    if outcome == PatchOutcome::Applied {
        let _leaked_trampoline: usize = trampoline_page.defuse();
    }
    outcome
}

/// Searches above and below `module_base` within ±1.5 GiB for a free nearby RW page.
#[cfg(windows)]
fn allocate_nearby_rw_page(module_base: usize, image_size: usize, size: usize) -> Option<usize> {
    if module_base == 0 || image_size == 0 || size == 0 {
        return None;
    }
    let mut sys_info: SYSTEM_INFO = SYSTEM_INFO::default();
    // SAFETY: `GetSystemInfo` populates the provided `SYSTEM_INFO` struct.
    unsafe {
        GetSystemInfo(&raw mut sys_info);
    }
    let granularity: usize = usize::try_from(sys_info.dwAllocationGranularity)
        .ok()
        .filter(|value: &usize| *value > 0)
        .unwrap_or(DEFAULT_ALLOC_GRANULARITY);
    let min_app_addr: usize = sys_info.lpMinimumApplicationAddress as usize;
    let max_app_addr: usize = sys_info.lpMaximumApplicationAddress as usize;

    let search_after_limit: usize = module_base
        .saturating_add(TRAMPOLINE_MAX_DISTANCE)
        .min(max_app_addr);
    if let Some(search_after_start) = module_base
        .checked_add(image_size)
        .and_then(|end: usize| align_up(end, granularity))
    {
        if let Some(addr) =
            search_free_slot_ascending(search_after_start, search_after_limit, granularity, size)
        {
            return Some(addr);
        }
    }

    let search_before_floor: usize = module_base
        .saturating_sub(TRAMPOLINE_MAX_DISTANCE)
        .max(min_app_addr);
    let search_before_start: usize = align_down(module_base, granularity)?;
    search_free_slot_descending(search_before_start, search_before_floor, granularity, size)
}

/// Scans upward through virtual memory for a free aligned slot to commit as RW.
#[cfg(windows)]
fn search_free_slot_ascending(
    start: usize,
    limit: usize,
    granularity: usize,
    size: usize,
) -> Option<usize> {
    let mut cursor: usize = start;
    while cursor < limit {
        let mut mbi: MEMORY_BASIC_INFORMATION = MEMORY_BASIC_INFORMATION::default();
        // SAFETY: Querying virtual address space layout with `VirtualQuery` is read-only.
        let queried: usize = unsafe {
            VirtualQuery(
                Some(cursor as *const c_void),
                &raw mut mbi,
                std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
            )
        };
        if queried == 0 {
            break;
        }
        let region_base: usize = mbi.BaseAddress as usize;
        let region_end: usize = region_base.saturating_add(mbi.RegionSize);
        if mbi.State == MEM_FREE {
            if let Some(candidate) = align_up(cursor.max(region_base), granularity) {
                let fits: bool = candidate
                    .checked_add(size)
                    .is_some_and(|end: usize| end <= region_end && end <= limit);
                if fits {
                    if let Some(allocated) = try_commit_rw(candidate, size) {
                        return Some(allocated);
                    }
                }
            }
        }
        if region_end <= cursor {
            break;
        }
        cursor = region_end;
    }
    None
}

/// Scans downward through virtual memory for a free aligned slot to commit as RW.
#[cfg(windows)]
fn search_free_slot_descending(
    start: usize,
    floor: usize,
    granularity: usize,
    size: usize,
) -> Option<usize> {
    let mut cursor: usize = start;
    while cursor > floor {
        let Some(probe): Option<usize> = cursor.checked_sub(granularity) else {
            break;
        };
        if probe < floor {
            break;
        }
        let mut mbi: MEMORY_BASIC_INFORMATION = MEMORY_BASIC_INFORMATION::default();
        // SAFETY: Querying virtual address space layout with `VirtualQuery` is read-only.
        let queried: usize = unsafe {
            VirtualQuery(
                Some(probe as *const c_void),
                &raw mut mbi,
                std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
            )
        };
        if queried == 0 {
            break;
        }
        let region_base: usize = mbi.BaseAddress as usize;
        let region_end: usize = region_base.saturating_add(mbi.RegionSize);
        if mbi.State == MEM_FREE {
            if let Some(candidate) = align_down(probe, granularity) {
                let fits: bool = candidate >= region_base
                    && candidate
                        .checked_add(size)
                        .is_some_and(|end: usize| end <= region_end);
                if fits {
                    if let Some(allocated) = try_commit_rw(candidate, size) {
                        return Some(allocated);
                    }
                }
            }
        }
        if region_base >= cursor {
            break;
        }
        cursor = region_base;
    }
    None
}

/// Attempts to reserve and commit a `PAGE_READWRITE` region at `address`.
#[cfg(windows)]
fn try_commit_rw(address: usize, size: usize) -> Option<usize> {
    // SAFETY: Requesting a fresh private `PAGE_READWRITE` page at a free virtual address.
    let ptr: *mut c_void = unsafe {
        VirtualAlloc(
            Some(address as *const c_void),
            size,
            MEM_COMMIT | MEM_RESERVE,
            PAGE_READWRITE,
        )
    };
    if ptr.is_null() {
        None
    } else {
        Some(ptr as usize)
    }
}

/// Temporarily marks `target_addr` writable via `VirtualProtectGuard`, writes bytes, and flushes icache.
#[cfg(windows)]
fn write_protected_code(target_addr: usize, replacement: &[u8]) -> PatchOutcome {
    // SAFETY: `target_addr..target_addr + replacement.len()` was bounds-checked inside the
    // verified process image before calling `write_protected_code`.
    let Some(protect_guard): Option<VirtualProtectGuard> = (unsafe {
        VirtualProtectGuard::acquire(target_addr, replacement.len(), PAGE_EXECUTE_READWRITE)
    }) else {
        return PatchOutcome::MemoryError;
    };

    // SAFETY: `target_addr` is now writable for `replacement.len()` bytes inside the process image.
    unsafe {
        std::ptr::copy_nonoverlapping(
            replacement.as_ptr(),
            target_addr as *mut u8,
            replacement.len(),
        );
    }

    let _restored: bool = protect_guard.restore();

    // SAFETY: Ensures CPU instruction prefetch buffers observe the patched machine code.
    let _flush_ok: Result<(), windows::core::Error> = unsafe {
        FlushInstructionCache(
            GetCurrentProcess(),
            Some(target_addr as *const c_void),
            replacement.len(),
        )
    };

    PatchOutcome::Applied
}
