//! Types for binary detour patching, FFI function signatures, and hook initialization reporting.

#[cfg(windows)]
use std::ffi::c_void;

/// Function signature for `FSocketBSD::RecvFrom` (Win64 ABI).
#[cfg(windows)]
pub type RecvFromFn =
    unsafe extern "system" fn(*mut c_void, *mut u8, i32, *mut i32, *mut c_void, u32) -> u8;

/// Function signature for `FSocketBSD::Close` (Win64 ABI).
#[cfg(windows)]
pub type CloseFn = unsafe extern "system" fn(*mut c_void) -> u8;

/// Function signature for `UNetConnection::ReceivedPacket` (Win64 ABI).
#[cfg(windows)]
pub type ReceivedPacketFn = unsafe extern "system" fn(*mut c_void, *mut c_void, u8);

/// Result of attempting to encode or install a trampoline detour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DetourError {
    /// Address arithmetic overflowed `usize` / `i128`.
    AddressOverflow,
    /// Relative branch displacement exceeded signed 32-bit range.
    DisplacementOutOfRange,
    /// Expected prologue bytes did not match target memory.
    SignatureMismatch,
    /// Target RVA lies outside the PE image bounds.
    OutOfBounds,
    /// Virtual memory allocation or protection change failed.
    MemoryError,
}

/// Summary of hook installation performed during `DllMain` / initialization.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HookInstallReport {
    /// `true` if the host process filename matched `DreadHungerServer-Win64-Shipping.exe`.
    pub target_matched: bool,
    /// Number of detours installed (`3` on success: `RecvFrom`, `Close`, `ReceivedPacket`).
    pub hooks_installed: u8,
    /// Error code if installation failed on a matched target.
    pub error: Option<DetourError>,
}

/// Sealed trampoline entrypoints and target-site patch bytes ready to apply.
#[cfg(windows)]
#[derive(Debug)]
pub struct PreparedTrampolines {
    /// Address of original `FSocketBSD::RecvFrom` trampoline in the `RX` page.
    pub recv_orig_addr: usize,
    /// Address of original `FSocketBSD::Close` trampoline in the `RX` page.
    pub close_orig_addr: usize,
    /// Address of original `UNetConnection::ReceivedPacket` trampoline in the `RX` page.
    pub recv_pkt_orig_addr: usize,
    /// Patched prologue bytes for `FSocketBSD::RecvFrom`.
    pub recv_site_patch: Vec<u8>,
    /// Patched prologue bytes for `FSocketBSD::Close`.
    pub close_site_patch: Vec<u8>,
    /// Patched prologue bytes for `UNetConnection::ReceivedPacket`.
    pub recv_pkt_site_patch: Vec<u8>,
}
