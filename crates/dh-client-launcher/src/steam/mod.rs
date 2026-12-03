mod detect;
mod launch;

pub use detect::{
    classify_steam_readiness, normalize_steam_reg_path, probe_steam_readiness,
    read_steam_active_process, read_steam_install_hints, resolve_steam_launch_target,
};
pub use launch::{
    ensure_steam_ready, ensure_steam_ready_with_ops, format_steam_confirm_required_error,
    spawn_steam_client,
};
