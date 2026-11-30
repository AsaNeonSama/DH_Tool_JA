/// Outcome of attempting to install a single machine-code detour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatchOutcome {
    /// Patch bytes were written cleanly.
    Applied,
    /// Target bytes already matched the patched sequence.
    AlreadyApplied,
    /// Target address fell outside the mapped PE image.
    OutOfBounds,
    /// Target bytes did not match the expected prologue signature.
    SignatureMismatch,
    /// Memory allocation or protection change failed.
    MemoryError,
}

/// Errors that can arise while encoding x86-64 trampoline jump instructions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrampolineError {
    /// Target displacement exceeded signed 32-bit `jmp rel32` range.
    DisplacementOutOfRange,
    /// Address arithmetic overflowed `usize` or `i128`.
    AddressOverflow,
}

/// Static descriptor of an inline function detour inside `DreadHunger-Win64-Shipping.exe`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DetourSpec {
    /// Human-readable symbol name for diagnostic logging.
    pub name: &'static str,
    /// Relative virtual address inside `DreadHunger-Win64-Shipping.exe`.
    pub rva: usize,
    /// Expected leading RIP-independent prologue bytes stolen into the original-call trampoline.
    pub expected_prologue: &'static [u8],
}

/// Runtime binding connecting a [`DetourSpec`] to its Rust handler and original-trampoline setter.
#[cfg(windows)]
#[derive(Clone, Copy)]
pub(crate) struct DetourBinding {
    /// Target detour descriptor.
    pub spec: &'static DetourSpec,
    /// Function pointer address of the Rust detour handler.
    pub handler_addr: usize,
    /// Callback storing the executable original-call trampoline address.
    pub register_orig: fn(usize),
}

/// Queued site patch written after the trampoline page flips strictly `RW -> RX`.
#[cfg(windows)]
pub(crate) struct PendingSitePatch {
    /// Symbol name for logging.
    pub name: &'static str,
    /// Absolute virtual address of the patched function entry.
    pub site_addr: usize,
    /// Replacement `jmp rel32` + `nop` padding bytes.
    pub patch_bytes: Vec<u8>,
    /// Virtual address of the executable original-call trampoline stub on the `RX` page.
    pub orig_addr: usize,
    /// Callback storing `orig_addr` once the trampoline page has transitioned to `RX`.
    pub register_orig: fn(usize),
}

/// Mutable builder laying out relay and original-call stubs inside a private `RW` page.
#[cfg(windows)]
pub(crate) struct TrampolinePageBuilder<'a> {
    /// Loaded `DreadHunger-Win64-Shipping.exe` base address.
    pub module_base: usize,
    /// Parsed PE `SizeOfImage` byte bound.
    pub image_size: usize,
    /// Base address of the allocated private trampoline page.
    pub page_addr: usize,
    /// Mutable view over the trampoline page while still `PAGE_READWRITE`.
    pub page_slice: &'a mut [u8],
    /// Next free byte offset inside `page_slice`.
    pub cursor: usize,
    /// Pending site patches ready to write once the page flips to `PAGE_EXECUTE_READ`.
    pub pending_patches: Vec<PendingSitePatch>,
}

/// Aggregate summary returned by [`crate::install_totem_spells_companion_if_target`].
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct PatchReport {
    /// Number of detours newly applied.
    pub applied: usize,
    /// Number of detours already present.
    pub already_applied: usize,
    /// Number of detours skipped due to mismatch, bounds, or memory errors.
    pub skipped: usize,
}
