/// Declarative specification for an x86-64 function-entry inline detour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DetourSpec {
    /// Human-readable symbol name for diagnostics.
    pub name: &'static str,
    /// Relative virtual address inside `DreadHunger-Win64-Shipping.exe`.
    pub rva: usize,
    /// Exact RIP-independent leading instruction bytes expected at `rva`.
    pub expected_prologue: &'static [u8],
}

/// Declarative specification for an in-place verified machine-code byte patch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BytePatchSpec {
    /// Human-readable symbol name for diagnostics.
    pub name: &'static str,
    /// Relative virtual address inside `DreadHunger-Win64-Shipping.exe`.
    pub rva: usize,
    /// Exact vanilla bytes expected at `rva` prior to patching.
    pub expected: &'static [u8],
    /// Exact replacement bytes of identical length written to `rva`.
    pub replacement: &'static [u8],
}

/// Runtime binding pairing a static [`DetourSpec`] with its handler address and trampoline setter.
#[cfg(windows)]
#[derive(Clone, Copy)]
pub(crate) struct DetourBinding {
    /// Static target symbol and expected prologue specification.
    pub(crate) spec: &'static DetourSpec,
    /// Entry virtual address of the Rust `extern "system"` detour callback.
    pub(crate) handler_addr: usize,
    /// Callback storing the generated original-call `RX` trampoline address.
    pub(crate) register_orig: fn(usize),
}

/// Outcome of attempting to install an inline detour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatchOutcome {
    /// Detour bytes were verified and installed cleanly.
    Applied,
    /// Detour was already present at the target site.
    AlreadyApplied,
    /// Target RVA or length fell outside the mapped image bounds.
    OutOfBounds,
    /// Target bytes did not match the expected vanilla client prologue.
    SignatureMismatch,
    /// Win32 virtual memory allocation or protection change failed.
    MemoryError,
}

/// Aggregate summary of a client console hook installation pass.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PatchReport {
    /// True when the current process matched `DreadHunger-Win64-Shipping.exe`.
    pub target_matched: bool,
    /// Number of detours freshly applied.
    pub applied: usize,
    /// Number of detours already active.
    pub already_applied: usize,
    /// Number of detours skipped due to validation or memory errors.
    pub skipped: usize,
}

/// Pure x86-64 trampoline encoding failure modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrampolineError {
    /// Address arithmetic overflowed `usize` or `u64`.
    AddressOverflow,
    /// Signed 32-bit `jmp rel32` displacement exceeded `[-2 GiB, +2 GiB)`.
    DisplacementOutOfRange,
}

/// Staged site patch written only after the trampoline page is switched to `PAGE_EXECUTE_READ`.
#[cfg(windows)]
pub(crate) struct PendingSitePatch {
    /// Human-readable symbol name for diagnostics.
    pub(crate) name: &'static str,
    /// Virtual address of the function entry to overwrite with `E9 rel32` + NOPs.
    pub(crate) site_addr: usize,
    /// Replacement machine-code bytes matching the stolen prologue length.
    pub(crate) patch_bytes: Vec<u8>,
    /// Virtual address of the executable original-call trampoline stub on the `RX` page.
    pub(crate) orig_addr: usize,
    /// Callback storing `orig_addr` once the trampoline page has transitioned to `RX`.
    pub(crate) register_orig: fn(usize),
}

/// Mutable cursor over a private `PAGE_READWRITE` trampoline page prior to `RX` finalization.
#[cfg(windows)]
pub(crate) struct TrampolinePageBuilder<'a> {
    /// Loaded base virtual address of `DreadHunger-Win64-Shipping.exe`.
    pub(crate) module_base: usize,
    /// Validated PE `SizeOfImage` of `DreadHunger-Win64-Shipping.exe`.
    pub(crate) image_size: usize,
    /// Base virtual address of the private trampoline page.
    pub(crate) page_addr: usize,
    /// Writable view of the private trampoline page.
    pub(crate) page_slice: &'a mut [u8],
    /// Next free byte offset inside `page_slice`.
    pub(crate) cursor: usize,
    /// Staged code site patches waiting for the `RW -> RX` transition.
    pub(crate) pending_patches: Vec<PendingSitePatch>,
}
