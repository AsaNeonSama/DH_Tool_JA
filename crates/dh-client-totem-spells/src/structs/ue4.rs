/// UE4 `FString` memory layout (`TArray<TCHAR>` on Windows x64, 16 bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UeFString {
    /// Pointer to NUL-terminated UTF-16LE buffer (`nullptr` when empty).
    pub data: usize,
    /// Active element count (`ArrayNum`, normally includes trailing NUL when non-empty).
    pub num: i32,
    /// Allocated element capacity (`ArrayMax`).
    pub max: i32,
}
