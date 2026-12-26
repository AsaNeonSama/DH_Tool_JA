//! Process spawning, lifecycle handle management, Toolhelp32 enumeration, and remote PEB/OEP inspection.

mod handle;
mod pe;
mod snapshot;
mod spawn;

pub use crate::structs::process::{ProcessInfo, RemotePeEntry, SpawnOptions, SpawnedProcess};
pub use handle::{is_process_alive, is_process_alive_or_denied, terminate_process};
pub use pe::{
    parse_dos_lfanew, parse_pe32_plus_entry_rva, read_remote_peb_and_oep,
    resolve_pe32_plus_oep_from_headers,
};
pub use snapshot::{find_processes_by_name, list_processes};
pub use spawn::{
    build_command_line, build_unicode_environment_block, build_unicode_environment_block_filtered,
    shell_open_https_url, shell_open_uri, spawn_detached_gui, spawn_suspended,
    spawn_suspended_console, spawn_suspended_gui, validate_https_url,
};
