//! Remote x64 PEB query and bounds-checked PE32+ Original Entry Point resolution.

use std::ffi::c_void;
use std::mem::size_of;

use windows::core::{s, w};
use windows::Win32::Foundation::{HANDLE, HMODULE};
use windows::Win32::System::Diagnostics::Debug::ReadProcessMemory;
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};

use crate::consts::process::{
    DOS_HEADER_SIZE, DOS_LFANEW_OFFSET, DOS_MAGIC_MZ, IMAGE_FILE_MACHINE_AMD64,
    MAX_REASONABLE_LFANEW, MIN_OPTIONAL_HEADER64_SIZE, MIN_REASONABLE_LFANEW,
    NT_ADDRESS_OF_ENTRY_POINT_OFFSET, NT_HEADER_READ_SIZE, NT_MACHINE_OFFSET,
    NT_OPTIONAL_MAGIC_OFFSET, NT_SIGNATURE_OFFSET, NT_SIZE_OF_HEADERS_OFFSET,
    NT_SIZE_OF_IMAGE_OFFSET, NT_SIZE_OF_OPTIONAL_HEADER_OFFSET, PE32_PLUS_OPTIONAL_MAGIC,
    PEB_IMAGE_BASE_OFFSET, PE_SIGNATURE, PROCESS_BASIC_INFORMATION_CLASS,
};
use crate::error::{from_windows_err, last_error, validate_raw_handle, Result, Win32Error};
use crate::structs::process::{
    NtQueryInformationProcessFn, ProcessBasicInformation, RemotePeEntry,
};

/// Reads a little-endian `u16` at `offset` from `buf` with bounds checks.
fn read_u16_le(buf: &[u8], offset: usize, field: &'static str) -> Result<u16> {
    let end: usize = offset
        .checked_add(2)
        .ok_or_else(|| Win32Error::InvalidPe(format!("{field} offset overflow")))?;
    let bytes: [u8; 2] = buf
        .get(offset..end)
        .and_then(|slice: &[u8]| slice.try_into().ok())
        .ok_or_else(|| Win32Error::InvalidPe(format!("truncated header while reading {field}")))?;
    Ok(u16::from_le_bytes(bytes))
}

/// Reads a little-endian `u32` at `offset` from `buf` with bounds checks.
fn read_u32_le(buf: &[u8], offset: usize, field: &'static str) -> Result<u32> {
    let end: usize = offset
        .checked_add(4)
        .ok_or_else(|| Win32Error::InvalidPe(format!("{field} offset overflow")))?;
    let bytes: [u8; 4] = buf
        .get(offset..end)
        .and_then(|slice: &[u8]| slice.try_into().ok())
        .ok_or_else(|| Win32Error::InvalidPe(format!("truncated header while reading {field}")))?;
    Ok(u32::from_le_bytes(bytes))
}

/// Validates an `IMAGE_DOS_HEADER` byte slice and returns its bounds-checked `e_lfanew` offset.
pub fn parse_dos_lfanew(dos_header: &[u8]) -> Result<u32> {
    if dos_header.len() < DOS_HEADER_SIZE {
        return Err(Win32Error::InvalidPe(format!(
            "DOS header too short: {} bytes (need at least {DOS_HEADER_SIZE})",
            dos_header.len()
        )));
    }
    let dos_magic: u16 = read_u16_le(dos_header, 0, "IMAGE_DOS_HEADER.e_magic")?;
    if dos_magic != DOS_MAGIC_MZ {
        return Err(Win32Error::InvalidPe(format!(
            "invalid DOS signature {dos_magic:#06x}"
        )));
    }
    let e_lfanew: u32 = read_u32_le(dos_header, DOS_LFANEW_OFFSET, "IMAGE_DOS_HEADER.e_lfanew")?;
    // Range check also rejects negative signed `LONG` values because `MAX_REASONABLE_LFANEW < i32::MAX`.
    if !(MIN_REASONABLE_LFANEW..=MAX_REASONABLE_LFANEW).contains(&e_lfanew) {
        return Err(Win32Error::InvalidPe(format!(
            "unreasonable e_lfanew: {e_lfanew:#x}"
        )));
    }
    Ok(e_lfanew)
}

/// Validates an `IMAGE_NT_HEADERS64` prefix slice and returns its bounds-checked
/// `OptionalHeader.AddressOfEntryPoint` RVA.
pub fn parse_pe32_plus_entry_rva(nt_header: &[u8], e_lfanew: u32) -> Result<u32> {
    if nt_header.len() < NT_HEADER_READ_SIZE {
        return Err(Win32Error::InvalidPe(format!(
            "NT header too short: {} bytes (need at least {NT_HEADER_READ_SIZE})",
            nt_header.len()
        )));
    }

    let pe_sig: u32 = read_u32_le(nt_header, NT_SIGNATURE_OFFSET, "IMAGE_NT_HEADERS.Signature")?;
    if pe_sig != PE_SIGNATURE {
        return Err(Win32Error::InvalidPe(format!(
            "invalid PE signature {pe_sig:#010x}"
        )));
    }

    let machine: u16 = read_u16_le(nt_header, NT_MACHINE_OFFSET, "IMAGE_FILE_HEADER.Machine")?;
    if machine != IMAGE_FILE_MACHINE_AMD64 {
        return Err(Win32Error::InvalidPe(format!(
            "target is not x86_64 PE (Machine={machine:#06x})"
        )));
    }

    let opt_size: u16 = read_u16_le(
        nt_header,
        NT_SIZE_OF_OPTIONAL_HEADER_OFFSET,
        "IMAGE_FILE_HEADER.SizeOfOptionalHeader",
    )?;
    if opt_size < MIN_OPTIONAL_HEADER64_SIZE {
        return Err(Win32Error::InvalidPe(format!(
            "SizeOfOptionalHeader too small: {opt_size:#06x} (min {MIN_OPTIONAL_HEADER64_SIZE:#06x})"
        )));
    }

    let opt_magic: u16 = read_u16_le(
        nt_header,
        NT_OPTIONAL_MAGIC_OFFSET,
        "IMAGE_OPTIONAL_HEADER64.Magic",
    )?;
    if opt_magic != PE32_PLUS_OPTIONAL_MAGIC {
        return Err(Win32Error::InvalidPe(format!(
            "target is not PE32+ (OptionalHeader.Magic={opt_magic:#06x})"
        )));
    }

    let entry_point_rva: u32 = read_u32_le(
        nt_header,
        NT_ADDRESS_OF_ENTRY_POINT_OFFSET,
        "IMAGE_OPTIONAL_HEADER64.AddressOfEntryPoint",
    )?;
    if entry_point_rva == 0 {
        return Err(Win32Error::InvalidPe(
            "AddressOfEntryPoint is zero".to_string(),
        ));
    }

    let size_of_image: u32 = read_u32_le(
        nt_header,
        NT_SIZE_OF_IMAGE_OFFSET,
        "IMAGE_OPTIONAL_HEADER64.SizeOfImage",
    )?;
    if size_of_image == 0 || entry_point_rva >= size_of_image {
        return Err(Win32Error::InvalidPe(format!(
            "AddressOfEntryPoint ({entry_point_rva:#x}) exceeds SizeOfImage ({size_of_image:#x})"
        )));
    }

    let size_of_headers: u32 = read_u32_le(
        nt_header,
        NT_SIZE_OF_HEADERS_OFFSET,
        "IMAGE_OPTIONAL_HEADER64.SizeOfHeaders",
    )?;
    let nt_header_end: u64 = u64::from(e_lfanew)
        .checked_add(NT_HEADER_READ_SIZE as u64)
        .ok_or_else(|| Win32Error::InvalidPe("NT header end offset overflow".to_string()))?;
    if size_of_headers != 0
        && (size_of_headers > size_of_image || nt_header_end > u64::from(size_of_headers))
    {
        return Err(Win32Error::InvalidPe(format!(
            "inconsistent SizeOfHeaders ({size_of_headers:#x}) for e_lfanew={e_lfanew:#x}, SizeOfImage={size_of_image:#x}"
        )));
    }

    Ok(entry_point_rva)
}

/// Resolves and validates a [`RemotePeEntry`] from pre-read DOS and NT header slices using
/// checked arithmetic and strict PE32+ bounds checks.
pub fn resolve_pe32_plus_oep_from_headers(
    peb_address: u64,
    image_base: u64,
    dos_header: &[u8],
    nt_header: &[u8],
) -> Result<RemotePeEntry> {
    if peb_address == 0 {
        return Err(Win32Error::InvalidPe(
            "remote PEB base address is null".to_string(),
        ));
    }
    if image_base == 0 {
        return Err(Win32Error::InvalidPe(
            "remote ImageBaseAddress is null".to_string(),
        ));
    }
    let e_lfanew: u32 = parse_dos_lfanew(dos_header)?;
    let _: u64 = image_base
        .checked_add(u64::from(e_lfanew))
        .ok_or_else(|| Win32Error::InvalidPe("remote NT header address overflow".to_string()))?;

    let entry_point_rva: u32 = parse_pe32_plus_entry_rva(nt_header, e_lfanew)?;
    let oep: u64 = image_base
        .checked_add(u64::from(entry_point_rva))
        .ok_or_else(|| Win32Error::InvalidPe("remote OEP address overflow".to_string()))?;

    Ok(RemotePeEntry {
        peb_address,
        image_base,
        entry_point_rva,
        oep,
    })
}

/// Reads exactly `buf.len()` bytes from remote address `addr`, rejecting null addresses or short reads.
fn read_exact_remote(handle: HANDLE, addr: u64, buf: &mut [u8]) -> Result<()> {
    if buf.is_empty() {
        return Ok(());
    }
    if addr == 0 {
        return Err(Win32Error::InvalidPe(
            "attempted ReadProcessMemory from null address".to_string(),
        ));
    }
    let mut bytes_read: usize = 0;
    // SAFETY: `handle` is a valid remote process handle and `buf` provides `buf.len()` writable bytes.
    unsafe {
        ReadProcessMemory(
            handle,
            addr as *const c_void,
            buf.as_mut_ptr().cast::<c_void>(),
            buf.len(),
            Some(&raw mut bytes_read),
        )
    }
    .map_err(|e: windows::core::Error| from_windows_err("ReadProcessMemory", &e))?;

    if bytes_read != buf.len() {
        return Err(Win32Error::InvalidPe(format!(
            "short ReadProcessMemory at {addr:#x}: expected {} bytes, got {bytes_read}",
            buf.len()
        )));
    }
    Ok(())
}

/// Reads the remote x64 process's PEB (`NtQueryInformationProcess`), extracts
/// `ImageBaseAddress` at `PEB + 0x10`, parses the PE32+ headers, and returns
/// the Original Entry Point (`OEP = ImageBase + AddressOfEntryPoint`).
pub fn read_remote_peb_and_oep(process_handle: isize) -> Result<RemotePeEntry> {
    let handle: HANDLE = validate_raw_handle(process_handle)?;

    // SAFETY: `ntdll.dll` is permanently loaded in every Win32 process; `w!("ntdll.dll")` is a static NUL-terminated wide string.
    let ntdll: HMODULE = unsafe { GetModuleHandleW(w!("ntdll.dll")) }
        .map_err(|e: windows::core::Error| from_windows_err("GetModuleHandleW(ntdll.dll)", &e))?;
    // SAFETY: `ntdll` is a valid module handle and `s!("NtQueryInformationProcess")` is a static NUL-terminated ASCII string.
    let proc_addr: unsafe extern "system" fn() -> isize =
        unsafe { GetProcAddress(ntdll, s!("NtQueryInformationProcess")) }
            .ok_or_else(|| last_error("GetProcAddress(NtQueryInformationProcess)"))?;
    // SAFETY: `NtQueryInformationProcess` in `ntdll.dll` has the exact `extern "system"` signature of `NtQueryInformationProcessFn`.
    let nt_query: NtQueryInformationProcessFn = unsafe {
        std::mem::transmute::<unsafe extern "system" fn() -> isize, NtQueryInformationProcessFn>(
            proc_addr,
        )
    };

    let mut pbi: ProcessBasicInformation = ProcessBasicInformation::default();
    let pbi_len: u32 = u32::try_from(size_of::<ProcessBasicInformation>()).map_err(
        |_: std::num::TryFromIntError| {
            Win32Error::InvalidPe("ProcessBasicInformation size exceeds u32".to_string())
        },
    )?;
    let mut ret_len: u32 = 0;
    // SAFETY: `handle` is validated, `&raw mut pbi` points to writable `ProcessBasicInformation` of size `pbi_len`, and `&raw mut ret_len` is writable.
    let status: i32 = unsafe {
        nt_query(
            handle,
            PROCESS_BASIC_INFORMATION_CLASS,
            (&raw mut pbi).cast::<c_void>(),
            pbi_len,
            &raw mut ret_len,
        )
    };
    if status < 0 {
        return Err(Win32Error::NtStatus {
            api: "NtQueryInformationProcess",
            status,
        });
    }
    if pbi.peb_base_address == 0 {
        return Err(Win32Error::InvalidPe(
            "remote PEB base address is null".to_string(),
        ));
    }

    // x64 PEB.ImageBaseAddress is at offset +0x10.
    let image_base_field_addr: u64 = pbi
        .peb_base_address
        .checked_add(PEB_IMAGE_BASE_OFFSET)
        .ok_or_else(|| {
            Win32Error::InvalidPe("remote PEB image base address overflow".to_string())
        })?;
    let mut image_base_bytes: [u8; 8] = [0u8; 8];
    read_exact_remote(handle, image_base_field_addr, &mut image_base_bytes)?;
    let image_base: u64 = u64::from_le_bytes(image_base_bytes);
    if image_base == 0 {
        return Err(Win32Error::InvalidPe(
            "remote ImageBaseAddress is null".to_string(),
        ));
    }

    // Read IMAGE_DOS_HEADER (64 bytes) and extract `e_lfanew`.
    let mut dos_header: [u8; DOS_HEADER_SIZE] = [0u8; DOS_HEADER_SIZE];
    read_exact_remote(handle, image_base, &mut dos_header)?;
    let e_lfanew: u32 = parse_dos_lfanew(&dos_header)?;

    // Read PE signature (4) + IMAGE_FILE_HEADER (20) + first 64 bytes of IMAGE_OPTIONAL_HEADER64.
    let nt_header_addr: u64 = image_base
        .checked_add(u64::from(e_lfanew))
        .ok_or_else(|| Win32Error::InvalidPe("remote NT header address overflow".to_string()))?;
    let mut nt_header: [u8; NT_HEADER_READ_SIZE] = [0u8; NT_HEADER_READ_SIZE];
    read_exact_remote(handle, nt_header_addr, &mut nt_header)?;

    let entry_point_rva: u32 = parse_pe32_plus_entry_rva(&nt_header, e_lfanew)?;
    let oep: u64 = image_base
        .checked_add(u64::from(entry_point_rva))
        .ok_or_else(|| Win32Error::InvalidPe("remote OEP address overflow".to_string()))?;

    Ok(RemotePeEntry {
        peb_address: pbi.peb_base_address,
        image_base,
        entry_point_rva,
        oep,
    })
}
