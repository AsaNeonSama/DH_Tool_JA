//! PEB, PE32+ header parsing, and Toolhelp32 process enumeration constants.

/// `PROCESSINFOCLASS::ProcessBasicInformation` discriminant for `NtQueryInformationProcess`.
pub const PROCESS_BASIC_INFORMATION_CLASS: u32 = 0;
/// Byte offset of `ImageBaseAddress` within the x64 Windows `PEB` structure.
pub const PEB_IMAGE_BASE_OFFSET: u64 = 0x10;
/// Fixed byte size of `IMAGE_DOS_HEADER`.
pub const DOS_HEADER_SIZE: usize = 64;
/// Little-endian `"MZ"` signature expected in `IMAGE_DOS_HEADER.e_magic`.
pub const DOS_MAGIC_MZ: u16 = 0x5A4D;
/// Byte offset of `e_lfanew` inside `IMAGE_DOS_HEADER`.
pub const DOS_LFANEW_OFFSET: usize = 0x3C;
/// Minimum valid `e_lfanew` offset (immediately after the 64-byte DOS header).
pub const MIN_REASONABLE_LFANEW: u32 = 0x40;
/// Maximum accepted `e_lfanew` offset (1 MiB, also below `i32::MAX` to reject negative `LONG`s).
pub const MAX_REASONABLE_LFANEW: u32 = 0x0010_0000;
/// Byte count read from `IMAGE_NT_HEADERS64` covering `Signature`, `FileHeader`, and required `OptionalHeader` fields.
pub const NT_HEADER_READ_SIZE: usize = 0x58;
/// Byte offset of `IMAGE_NT_HEADERS.Signature` within the NT header slice.
pub const NT_SIGNATURE_OFFSET: usize = 0x00;
/// Byte offset of `IMAGE_FILE_HEADER.Machine` within the NT header slice.
pub const NT_MACHINE_OFFSET: usize = 0x04;
/// Byte offset of `IMAGE_FILE_HEADER.SizeOfOptionalHeader` within the NT header slice.
pub const NT_SIZE_OF_OPTIONAL_HEADER_OFFSET: usize = 0x14;
/// Byte offset of `IMAGE_OPTIONAL_HEADER64.Magic` within the NT header slice.
pub const NT_OPTIONAL_MAGIC_OFFSET: usize = 0x18;
/// Minimum `SizeOfOptionalHeader` required to cover up through `SizeOfHeaders`.
pub const MIN_OPTIONAL_HEADER64_SIZE: u16 = 0x40;
/// Little-endian `"PE\0\0"` signature expected at `IMAGE_NT_HEADERS.Signature`.
pub const PE_SIGNATURE: u32 = 0x0000_4550;
/// COFF machine type constant for `x86_64` (`IMAGE_FILE_MACHINE_AMD64`).
pub const IMAGE_FILE_MACHINE_AMD64: u16 = 0x8664;
/// Optional header magic constant for PE32+ (64-bit) executables (`IMAGE_NT_OPTIONAL_HDR64_MAGIC`).
pub const PE32_PLUS_OPTIONAL_MAGIC: u16 = 0x020B;
/// Byte offset of `OptionalHeader.AddressOfEntryPoint` within the NT header slice.
pub const NT_ADDRESS_OF_ENTRY_POINT_OFFSET: usize = 0x28;
/// Byte offset of `OptionalHeader.SizeOfImage` within the NT header slice.
pub const NT_SIZE_OF_IMAGE_OFFSET: usize = 0x50;
/// Byte offset of `OptionalHeader.SizeOfHeaders` within the NT header slice.
pub const NT_SIZE_OF_HEADERS_OFFSET: usize = 0x54;
/// Hard upper bound on process entries read from a single Toolhelp32 snapshot.
pub const MAX_SNAPSHOT_PROCESSES: usize = 262_144;

const _: () = assert!(DOS_LFANEW_OFFSET + 4 <= DOS_HEADER_SIZE);
const _: () = assert!(MIN_REASONABLE_LFANEW as usize == DOS_HEADER_SIZE);
const _: () = assert!(NT_SIGNATURE_OFFSET + 4 <= NT_HEADER_READ_SIZE);
const _: () = assert!(NT_MACHINE_OFFSET + 2 <= NT_HEADER_READ_SIZE);
const _: () = assert!(NT_SIZE_OF_OPTIONAL_HEADER_OFFSET + 2 <= NT_HEADER_READ_SIZE);
const _: () = assert!(NT_OPTIONAL_MAGIC_OFFSET + 2 <= NT_HEADER_READ_SIZE);
const _: () = assert!(NT_ADDRESS_OF_ENTRY_POINT_OFFSET + 4 <= NT_HEADER_READ_SIZE);
const _: () = assert!(NT_SIZE_OF_IMAGE_OFFSET + 4 <= NT_HEADER_READ_SIZE);
const _: () = assert!(NT_SIZE_OF_HEADERS_OFFSET + 4 <= NT_HEADER_READ_SIZE);
const _: () = assert!(
    NT_OPTIONAL_MAGIC_OFFSET + (MIN_OPTIONAL_HEADER64_SIZE as usize) == NT_HEADER_READ_SIZE
);
