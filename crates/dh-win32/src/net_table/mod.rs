//! Bounded IPv4/IPv6 UDP and TCP listener queries via Windows IP Helper APIs.

use std::ffi::c_void;
use std::mem::size_of;

use windows::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, NO_ERROR};
use windows::Win32::NetworkManagement::IpHelper::{
    GetExtendedTcpTable, GetExtendedUdpTable, MIB_TCP6ROW_OWNER_PID, MIB_TCPROW_OWNER_PID,
    MIB_UDP6ROW_OWNER_PID, MIB_UDPROW_OWNER_PID, TCP_TABLE_OWNER_PID_LISTENER, UDP_TABLE_OWNER_PID,
};
use windows::Win32::Networking::WinSock::{AF_INET, AF_INET6};

use crate::consts::net_table::{
    IP_TABLE_EXTRA_BUFFER_SIZE, IP_TABLE_HEADER_SIZE, IP_TABLE_MIN_BUFFER_SIZE,
    IP_TABLE_QUERY_RETRIES, MAX_IP_TABLE_BUFFER_SIZE,
};
pub use crate::structs::net_table::UdpLookupResult;

/// Converts a `WinSock` network-byte-order port stored in the low 16 bits of a `u32` to host order.
#[inline]
fn port_from_network_dword(raw_port: u32) -> u16 {
    let le_bytes: [u8; 4] = raw_port.to_le_bytes();
    u16::from_be_bytes([le_bytes[0], le_bytes[1]])
}

/// Queries a growable Win32 IP Helper table buffer with a strict retry cap and maximum byte limit
/// to prevent infinite loops or unbounded memory allocation when table size changes concurrently.
#[must_use]
pub fn fetch_growing_buffer_bounded<F>(
    max_retries: u8,
    min_buf_size: usize,
    extra_buf_size: usize,
    max_buf_size: usize,
    mut query: F,
) -> Option<Vec<u8>>
where
    F: FnMut(Option<&mut [u8]>, &mut u32) -> u32,
{
    if max_retries == 0 || max_buf_size == 0 {
        return None;
    }

    let mut needed: u32 = 0;
    let initial_status: u32 = query(None, &mut needed);
    if initial_status != ERROR_INSUFFICIENT_BUFFER.0 && initial_status != NO_ERROR.0 {
        return None;
    }

    let mut alloc_size: usize = (needed as usize)
        .max(min_buf_size)
        .checked_add(extra_buf_size)?;
    if alloc_size == 0 || alloc_size > max_buf_size {
        return None;
    }
    let mut buf: Vec<u8> = vec![0u8; alloc_size];

    for attempt in 0u8..max_retries {
        let mut size_arg: u32 = u32::try_from(alloc_size).ok()?;
        let status: u32 = query(Some(buf.as_mut_slice()), &mut size_arg);
        if status == NO_ERROR.0 {
            return Some(buf);
        }
        if status != ERROR_INSUFFICIENT_BUFFER.0 {
            return None;
        }
        if attempt.saturating_add(1) >= max_retries {
            return None;
        }
        alloc_size = (size_arg as usize)
            .max(alloc_size)
            .checked_add(extra_buf_size)?;
        if alloc_size > max_buf_size {
            return None;
        }
        buf.resize(alloc_size, 0);
    }

    None
}

/// Adapts raw-pointer Win32 IP Helper table APIs onto [`fetch_growing_buffer_bounded`].
fn fetch_ip_table<F>(mut query: F) -> Option<Vec<u8>>
where
    F: FnMut(Option<*mut c_void>, &mut u32) -> u32,
{
    fetch_growing_buffer_bounded(
        IP_TABLE_QUERY_RETRIES,
        IP_TABLE_MIN_BUFFER_SIZE,
        IP_TABLE_EXTRA_BUFFER_SIZE,
        MAX_IP_TABLE_BUFFER_SIZE,
        |slice_opt: Option<&mut [u8]>, size: &mut u32| {
            let ptr_opt: Option<*mut c_void> =
                slice_opt.map(|slice: &mut [u8]| slice.as_mut_ptr().cast::<c_void>());
            query(ptr_opt, size)
        },
    )
}

/// Fetches the raw `MIB_UDPTABLE_OWNER_PID` / `MIB_UDP6TABLE_OWNER_PID` buffer for `address_family`.
fn fetch_udp_table(address_family: u32) -> Option<Vec<u8>> {
    fetch_ip_table(|buf_ptr: Option<*mut c_void>, size: &mut u32| {
        // SAFETY: When `buf_ptr` is `None`, queries required byte count into `size`; when `Some(ptr)`,
        // `ptr` points to `*size as usize` writable bytes owned by `fetch_growing_buffer_bounded`.
        unsafe {
            GetExtendedUdpTable(
                buf_ptr,
                &raw mut *size,
                false,
                address_family,
                UDP_TABLE_OWNER_PID,
                0,
            )
        }
    })
}

/// Fetches the raw `MIB_TCPTABLE_OWNER_PID` / `MIB_TCP6TABLE_OWNER_PID` listener buffer for `address_family`.
fn fetch_tcp_listener_table(address_family: u32) -> Option<Vec<u8>> {
    fetch_ip_table(|buf_ptr: Option<*mut c_void>, size: &mut u32| {
        // SAFETY: When `buf_ptr` is `None`, queries required byte count into `size`; when `Some(ptr)`,
        // `ptr` points to `*size as usize` writable bytes owned by `fetch_growing_buffer_bounded`.
        unsafe {
            GetExtendedTcpTable(
                buf_ptr,
                &raw mut *size,
                false,
                address_family,
                TCP_TABLE_OWNER_PID_LISTENER,
                0,
            )
        }
    })
}

/// Parses and bounds-checks the entry count from an IP Helper table buffer header (`dwNumEntries`).
#[must_use]
pub fn bounded_ip_table_row_count(buf: &[u8], row_size: usize) -> Option<usize> {
    if row_size == 0 {
        return None;
    }
    let header_slice: &[u8] = buf.get(..IP_TABLE_HEADER_SIZE)?;
    let header_arr: [u8; 4] = header_slice.try_into().ok()?;
    let declared_count: usize = u32::from_le_bytes(header_arr) as usize;
    let max_rows: usize = buf.len().saturating_sub(IP_TABLE_HEADER_SIZE) / row_size;
    Some(declared_count.min(max_rows))
}

/// Iterates over validated POD rows `R` in an IP Helper table buffer until `inspect` returns `Some`.
fn scan_ip_table_rows<R: Copy, T, F>(buf: &[u8], mut inspect: F) -> Option<T>
where
    F: FnMut(R) -> Option<T>,
{
    let row_size: usize = size_of::<R>();
    // `safe_count` is bounded by `(buf.len() - IP_TABLE_HEADER_SIZE) / row_size`.
    let safe_count: usize = bounded_ip_table_row_count(buf, row_size)?;

    for idx in 0..safe_count {
        let offset: usize = IP_TABLE_HEADER_SIZE + idx * row_size;
        // SAFETY: `safe_count` ensures `offset + size_of::<R>() <= buf.len()` for every `idx`,
        // and `read_unaligned` handles arbitrary alignment.
        let row: R = unsafe { buf.as_ptr().add(offset).cast::<R>().read_unaligned() };
        if let Some(found) = inspect(row) {
            return Some(found);
        }
    }

    None
}

/// Queries a single IPv4 or IPv6 UDP owner-PID table for `port` and optional `expected_pid`.
fn query_udp_family<R: Copy, F>(
    address_family: u32,
    port: u16,
    expected_pid: Option<u32>,
    extract: F,
) -> UdpLookupResult
where
    F: Fn(R) -> (u32, u32),
{
    let Some(buf): Option<Vec<u8>> = fetch_udp_table(address_family) else {
        return UdpLookupResult {
            available: false,
            pid: None,
        };
    };
    if buf.len() < IP_TABLE_HEADER_SIZE {
        return UdpLookupResult {
            available: false,
            pid: None,
        };
    }

    let matched_pid: Option<u32> = scan_ip_table_rows::<R, u32, _>(&buf, |row: R| {
        let (raw_port, owner_pid): (u32, u32) = extract(row);
        if port_from_network_dword(raw_port) == port
            && expected_pid.is_none_or(|exp: u32| owner_pid == exp)
        {
            Some(owner_pid)
        } else {
            None
        }
    });

    UdpLookupResult {
        available: true,
        pid: matched_pid,
    }
}

/// Checks both IPv4 and IPv6 Windows UDP owner-PID tables for a listener bound to `port`.
/// When `expected_pid` is `Some(pid)`, only rows owned by that PID match.
#[must_use]
pub fn find_udp_listener_pid(port: u16, expected_pid: Option<u32>) -> UdpLookupResult {
    let v4: UdpLookupResult = query_udp_family::<MIB_UDPROW_OWNER_PID, _>(
        u32::from(AF_INET.0),
        port,
        expected_pid,
        |row: MIB_UDPROW_OWNER_PID| (row.dwLocalPort, row.dwOwningPid),
    );
    if v4.pid.is_some() {
        return v4;
    }

    let v6: UdpLookupResult = query_udp_family::<MIB_UDP6ROW_OWNER_PID, _>(
        u32::from(AF_INET6.0),
        port,
        expected_pid,
        |row: MIB_UDP6ROW_OWNER_PID| (row.dwLocalPort, row.dwOwningPid),
    );
    if v6.pid.is_some() {
        return v6;
    }

    UdpLookupResult {
        available: v4.available || v6.available,
        pid: None,
    }
}

/// Returns `true` if a TCP listener row matching `port` exists for `address_family`.
fn is_tcp_family_listening<R: Copy, F>(address_family: u32, port: u16, local_port: F) -> bool
where
    F: Fn(R) -> u32,
{
    let Some(buf): Option<Vec<u8>> = fetch_tcp_listener_table(address_family) else {
        return false;
    };
    scan_ip_table_rows::<R, (), _>(&buf, |row: R| {
        (port_from_network_dword(local_port(row)) == port).then_some(())
    })
    .is_some()
}

/// Returns `true` if any IPv4 or IPv6 TCP socket is currently listening on `port`.
#[must_use]
pub fn is_tcp_port_listening(port: u16) -> bool {
    is_tcp_family_listening::<MIB_TCPROW_OWNER_PID, _>(
        u32::from(AF_INET.0),
        port,
        |row: MIB_TCPROW_OWNER_PID| row.dwLocalPort,
    ) || is_tcp_family_listening::<MIB_TCP6ROW_OWNER_PID, _>(
        u32::from(AF_INET6.0),
        port,
        |row: MIB_TCP6ROW_OWNER_PID| row.dwLocalPort,
    )
}
