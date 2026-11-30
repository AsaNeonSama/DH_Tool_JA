//! Buffer sizing and retry constants for Windows IP Helper UDP/TCP table queries.

use std::mem::align_of;

use windows::Win32::NetworkManagement::IpHelper::{
    MIB_TCP6ROW_OWNER_PID, MIB_TCPROW_OWNER_PID, MIB_UDP6ROW_OWNER_PID, MIB_UDPROW_OWNER_PID,
};

/// Byte size of the leading `dwNumEntries` (`DWORD`) field in IP Helper table buffers.
pub const IP_TABLE_HEADER_SIZE: usize = 4;
/// Minimum initial allocation size in bytes for IP Helper table queries.
pub const IP_TABLE_MIN_BUFFER_SIZE: usize = 4096;
/// Extra slack bytes added to requested table sizes to absorb concurrent socket churn.
pub const IP_TABLE_EXTRA_BUFFER_SIZE: usize = 2048;
/// Hard upper bound (64 MiB) on growable IP Helper table allocations.
pub const MAX_IP_TABLE_BUFFER_SIZE: usize = 64 * 1024 * 1024;
/// Maximum retry attempts when `GetExtended{Udp,Tcp}Table` returns `ERROR_INSUFFICIENT_BUFFER`.
pub const IP_TABLE_QUERY_RETRIES: u8 = 4;

const _: () = assert!(align_of::<MIB_UDPROW_OWNER_PID>() <= IP_TABLE_HEADER_SIZE);
const _: () = assert!(align_of::<MIB_UDP6ROW_OWNER_PID>() <= IP_TABLE_HEADER_SIZE);
const _: () = assert!(align_of::<MIB_TCPROW_OWNER_PID>() <= IP_TABLE_HEADER_SIZE);
const _: () = assert!(align_of::<MIB_TCP6ROW_OWNER_PID>() <= IP_TABLE_HEADER_SIZE);
