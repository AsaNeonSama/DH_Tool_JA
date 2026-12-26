//! Typed Win32 wrappers for `DH_Tool_JA` (Job Objects, process management, PEB/OEP parsing,
//! IP Helper UDP/TCP tables, console/clipboard utilities, and local time).

pub mod console;
pub mod consts;
pub mod error;
pub mod job;
pub mod net_table;
pub mod process;
pub mod registry;
pub mod structs;
pub mod time;

pub use net_table::{find_udp_listener_pid, is_tcp_port_listening};
pub use process::{
    build_command_line, build_unicode_environment_block, build_unicode_environment_block_filtered,
    find_processes_by_name, is_process_alive, is_process_alive_or_denied, list_processes,
    read_remote_peb_and_oep, shell_open_https_url, shell_open_uri, spawn_detached_gui,
    spawn_suspended, spawn_suspended_console, spawn_suspended_gui, terminate_process,
    validate_https_url,
};
pub use registry::{read_reg_dword, read_reg_sz};
pub use structs::{
    JobObject, LocalTimeParts, ProcessInfo, RegRoot, RemotePeEntry, Result, SpawnOptions,
    SpawnedProcess, UdpLookupResult, Win32Error,
};
pub use time::get_local_time;
