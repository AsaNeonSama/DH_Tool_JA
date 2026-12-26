use std::collections::VecDeque;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use dh_updater::UpdateCheckResult;
use serde::{Deserialize, Serialize};
use tokio::sync::{mpsc, Mutex as AsyncMutex};
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

use crate::structs::config::{AppConfig, ConfigLoadOutcome};
use crate::structs::languages::ApiCode;
use crate::structs::mods::{ExtractedServerDll, ResolvedPatchScript};
use crate::structs::server::LaunchPlan;

/// Serializable map dropdown option sent to the server launcher UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MapOptionDto {
    /// Numeric selection key (`"1"`, `"2"`, `"3"`).
    pub key: String,
    /// UE4 persistent level name.
    pub id: String,
    /// Localized Japanese map label.
    pub label: String,
}

/// Serializable match rule settings exchanged between backend and frontend.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MatchSettingsDto {
    /// Maximum players allowed in the match (`1..=8`).
    pub max_players: u32,
    /// Number of in-game days before the blizzard starts (`2..=7`).
    pub days_before_blizzard: u32,
    /// Real-time duration of one in-game day in minutes (`5..=16`).
    pub day_minutes: u32,
    /// Wildlife damage multiplier (`0.25..=3.0`).
    pub predator_damage: f64,
    /// Cold intensity multiplier (`0.25..=3.0`).
    pub cold_intensity: f64,
    /// Hunger drain multiplier (`0.25..=3.0`).
    pub hunger_rate: f64,
    /// Coal burn rate multiplier (`0.1..=2.0`).
    pub coal_burn_rate: f64,
    /// Number of Thrall players (`0..=8`).
    pub thralls: u32,
}

/// Serializable descriptor for an always-on default auto-injected server MOD.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DefaultModDto {
    /// Stable patch identifier.
    pub id: String,
    /// Japanese script filename.
    pub file_name: String,
    /// Localized display label.
    pub label: String,
}

/// Serializable descriptor for a user-selectable MOD option shown in the MOD selector tab.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModOptionDto {
    /// Stable option identifier.
    pub id: String,
    /// 1-based menu number within its group.
    pub number: u32,
    /// Localized Japanese display label.
    pub label: String,
    /// Presentation kind (`"single"` or `"mode"`).
    pub kind: String,
    /// Optional client requirement badge (`"[PAK必須]"` or `"[DLL必須]"`).
    pub requirement_badge: Option<String>,
    /// Optional companion client artifact filename.
    pub requirement_detail: Option<String>,
    /// Optional concise Japanese description.
    pub description: Option<String>,
    /// Script or DLL filenames associated with this option.
    pub scripts: Vec<String>,
    /// Option IDs mutually exclusive with this option.
    pub conflicts_with: Vec<String>,
}

/// Serializable bidirectional MOD conflict pair rendered in the UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConflictPairDto {
    /// First conflicting MOD identifier.
    pub a_id: String,
    /// First conflicting MOD menu number.
    pub a_number: u32,
    /// First conflicting MOD localized label.
    pub a_label: String,
    /// Second conflicting MOD identifier.
    pub b_id: String,
    /// Second conflicting MOD menu number.
    pub b_number: u32,
    /// Second conflicting MOD localized label.
    pub b_label: String,
}

/// Partitioned MOD catalog bundled for initial GUI state hydration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModCatalogDto {
    /// Always-on default server protection scripts.
    pub default_mods: Vec<DefaultModDto>,
    /// Client-cooperation-required Content MODs (`[PAK必須]` / `[DLL必須]`).
    pub client_required_mods: Vec<ModOptionDto>,
    /// Practical server-only MODs (`1..=13`).
    pub practical_mods: Vec<ModOptionDto>,
    /// Fun/variant server-only MODs (`14..=22`).
    pub fun_mods: Vec<ModOptionDto>,
    /// Unique mutually exclusive MOD conflict pairs.
    pub conflict_pairs: Vec<ConflictPairDto>,
}

/// Borrowed parameters describing one dedicated server round spawn and injection.
pub struct GuiRoundSpawnSpec<'a> {
    /// Active server launcher configuration.
    pub config: &'a AppConfig,
    /// Formatted UE4 `<MapId>?...` launch argument.
    pub ue_map_argument: &'a str,
    /// UDP game server port assigned to this round.
    pub port: u16,
    /// 1-based monotonic supervisor round number.
    pub round: u64,
    /// Ordered resolved JS patch scripts to inject.
    pub patches: &'a [ResolvedPatchScript],
    /// Ordered extracted native server OEP DLLs to inject.
    pub dlls: &'a [ExtractedServerDll],
}

/// Initial state handed to the spawned GUI server supervisor background task.
pub struct GuiSupervisorBootstrap {
    /// Initial match launch plan.
    pub initial_plan: LaunchPlan,
    /// Pre-built JS patch script plan for round 1.
    pub initial_patches: Vec<ResolvedPatchScript>,
    /// Pre-extracted native server OEP DLLs for round 1.
    pub initial_dlls: Vec<ExtractedServerDll>,
    /// Snapshot of `AppConfig` active when the supervisor started.
    pub config: AppConfig,
}

/// Mutable supervisor plan state updated live when the user queues next-round changes.
pub struct GuiSupervisorPlanState {
    /// Launch plan used for the next server round.
    pub active_plan: LaunchPlan,
    /// Prepared JS scripts matching `active_plan`.
    pub patches: Vec<ResolvedPatchScript>,
    /// Prepared native server OEP DLLs matching `active_plan`.
    pub dlls: Vec<ExtractedServerDll>,
}

/// Parameters controlling a post-match restart countdown cycle.
pub struct GuiCountdownSpec {
    /// Clamped countdown length in seconds.
    pub wait_secs: u64,
    /// UDP port scheduled for the upcoming round.
    pub next_port: u16,
}

/// Generic `(value, label)` dropdown option used in the Admin Console catalog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConsoleChoiceDto {
    /// Machine value submitted in Admin Console requests.
    pub value: String,
    /// Localized Japanese display label.
    pub label: String,
}

/// Editable human character status property entry in the Admin Console catalog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConsoleStatusSpecDto {
    /// UE4 property name on `ADH_HumanCharacter`.
    pub value: String,
    /// Localized Japanese property label.
    pub label: String,
    /// `true` for boolean `0`/`1` toggle properties; `false` for numeric properties.
    pub is_toggle: bool,
}

/// Complete localized Admin Console dropdown and preset catalog sent to the frontend.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdminConsoleCatalogDto {
    /// Selectable player role choices.
    pub roles: Vec<ConsoleChoiceDto>,
    /// Selectable command type categories.
    pub command_types: Vec<ConsoleChoiceDto>,
    /// Selectable summon actor Blueprint classes.
    pub summons: Vec<ConsoleChoiceDto>,
    /// Preset Thrall spell charge values.
    pub spell_charges: Vec<ConsoleChoiceDto>,
    /// Preset blizzard intensity values.
    pub blizzard_intensities: Vec<ConsoleChoiceDto>,
    /// Preset `slomo` time scale values.
    pub slomos: Vec<ConsoleChoiceDto>,
    /// Editable human character properties.
    pub statuses: Vec<ConsoleStatusSpecDto>,
    /// Grantable inventory item Blueprint paths (44 items).
    pub items: Vec<ConsoleChoiceDto>,
    /// Quick-pick item quantity presets.
    pub item_counts: Vec<i64>,
    /// Preset inventory storage capacity limits.
    pub storages: Vec<ConsoleChoiceDto>,
}

/// Reload-resilient in-memory form draft for the in-app Admin Console tab.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConsoleDraftDto {
    /// Active Admin Console operation tab.
    pub operation: String,
    /// Target selector mode (`"role"` or custom).
    pub target_mode: String,
    /// Currently selected role key.
    pub target_role: String,
    /// Custom target player input value.
    pub custom_target: String,
    /// Auto-broadcast toggle state.
    pub auto_broadcast: bool,
    /// Selected console command preset key.
    pub console_order: String,
    /// Selected summon target class key.
    pub summon_target: String,
    /// Selected `setisthrall` argument (`"0"` or `"1"`).
    pub is_thrall: String,
    /// Selected spell charge preset string.
    pub spell_charge: String,
    /// Selected blizzard intensity preset string.
    pub blizzard_intensity: String,
    /// Selected `slomo` multiplier preset string.
    pub slomo: String,
    /// Selected `god` argument (`"0"` or `"1"`).
    pub god: String,
    /// Selected `endmatch` victory side argument (`"0"` or `"1"`).
    pub end_match: String,
    /// Raw custom console command text input.
    pub raw_command: String,
    /// Selected human status property name.
    pub status_prop: String,
    /// Selected boolean toggle value (`"0"` or `"1"`).
    pub status_toggle: String,
    /// Entered numeric status value text.
    pub status_number: String,
    /// Inventory item filter search string.
    pub item_filter: String,
    /// Selected inventory item Blueprint path.
    pub item_path: String,
    /// Entered item grant quantity text.
    pub item_count: String,
    /// Selected storage slot capacity string.
    pub storage_limit: String,
    /// Whether chat notification targets all players.
    pub chat_broadcast: bool,
    /// Draft chat notification text.
    pub chat_message: String,
}

/// Reload-resilient in-memory form draft for map, match rules, and MOD selections.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MatchDraftDto {
    /// Selected UE4 persistent map identifier.
    pub map_id: String,
    /// Draft match rule settings.
    pub settings: MatchSettingsDto,
    /// Selected 1-based client-required Content MOD numbers.
    pub selected_content_numbers: Vec<u32>,
    /// Selected 1-based server-only MOD numbers.
    pub selected_option_numbers: Vec<u32>,
}

/// Aggregate reload-resilient UI session draft synchronized between frontend and backend.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UiSessionDraftDto {
    /// Currently active top-level navigation tab identifier.
    pub active_tab: String,
    /// Admin Console form draft state.
    pub console_draft: ConsoleDraftDto,
    /// Unsaved configuration form draft.
    pub config_draft: AppConfig,
    /// Whether automatic restart watchdog is enabled.
    pub auto_restart_watchdog: bool,
    /// Map, rules, and MOD selection draft.
    pub match_draft: MatchDraftDto,
}

/// Tagged IPC request payload submitted by the in-app Admin Console tab.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum AdminConsoleActionRequestDto {
    /// Executes a console command on `player_name`.
    ConsoleCommand {
        /// Target role key or player identifier.
        #[serde(rename = "playerName")]
        player_name: String,
        /// Command line to dispatch.
        command: String,
        /// Whether to broadcast an in-game notice after execution.
        #[serde(rename = "autoBroadcast")]
        auto_broadcast: bool,
    },
    /// Sets a human character property on `player_name`.
    SetHuman {
        /// Target role key or player identifier.
        #[serde(rename = "playerName")]
        player_name: String,
        /// UE4 property name.
        #[serde(rename = "propName")]
        prop_name: String,
        /// Raw numeric/toggle value string.
        value: String,
        /// Whether to broadcast an in-game notice after execution.
        #[serde(rename = "autoBroadcast")]
        auto_broadcast: bool,
    },
    /// Grants an inventory item to `player_name`.
    AddItem {
        /// Target role key or player identifier.
        #[serde(rename = "playerName")]
        player_name: String,
        /// UE4 inventory item Blueprint path.
        #[serde(rename = "itemName")]
        item_name: String,
        /// Raw positive quantity string.
        count: String,
        /// Whether to broadcast an in-game notice after execution.
        #[serde(rename = "autoBroadcast")]
        auto_broadcast: bool,
    },
    /// Updates inventory storage capacity for `player_name`.
    SetStorage {
        /// Target role key or player identifier.
        #[serde(rename = "playerName")]
        player_name: String,
        /// Raw positive slot capacity string.
        limit: String,
        /// Whether to broadcast an in-game notice after execution.
        #[serde(rename = "autoBroadcast")]
        auto_broadcast: bool,
    },
    /// Sends a direct notification to `player_name` or broadcasts to all players.
    SendThrallMsg {
        /// Target role key (ignored when `broadcast` is `true`).
        #[serde(rename = "playerName")]
        player_name: String,
        /// Notification text body.
        msg: String,
        /// `true` to broadcast to all 8 roles; `false` for direct message.
        broadcast: bool,
    },
    /// Kicks `player_name` from the active match.
    KickPlayer {
        /// Target role key or player identifier.
        #[serde(rename = "playerName")]
        player_name: String,
        /// Whether to broadcast an in-game kick notice.
        #[serde(rename = "autoBroadcast")]
        auto_broadcast: bool,
    },
}

/// Serializable result returned to the frontend after executing an Admin Console action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdminConsoleActionResultDto {
    /// `true` when `status` equals `status_code::SUCCESS`.
    pub ok: bool,
    /// HTTP-like numeric status code.
    pub status: u16,
    /// Wire `ApiCode` classification.
    pub code: ApiCode,
    /// Localized Japanese toast message.
    pub message: String,
}

/// High-level lifecycle phase of the supervised dedicated server.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServerPhase {
    /// No dedicated server or supervisor task is active.
    Stopped,
    /// Initial round is spawning and injecting patches/DLLs.
    Launching,
    /// Dedicated server process is running and monitored by watchdog.
    Running,
    /// Waiting during post-match countdown before starting the next round.
    Countdown,
    /// Subsequent round is spawning and injecting patches/DLLs.
    Restarting,
    /// Graceful stop has been requested and supervisor cleanup is in flight.
    Stopping,
}

/// Per-script injection progress state shown in the server monitor panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PatchProgressStatus {
    /// Script has not yet reported load completion.
    Pending,
    /// Script reported successful `MOD_OK` load.
    Loaded,
    /// Script reported an initialization error (`INIT_ERR`).
    Error,
}

/// Grouping category displayed alongside each script in the patch progress list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PatchProgressCategory {
    /// Always-on default server script.
    Default,
    /// Client-cooperation-required Content MOD script.
    ClientRequired,
    /// Server-only selectable MOD script.
    ServerOnly,
}

/// Serializable progress item for a single JS patch script in the active round.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PatchProgressItemDto {
    /// 1-based injection order index.
    pub index: usize,
    /// Stable patch identifier.
    pub id: String,
    /// Japanese script filename.
    pub file_name: String,
    /// Localized display label.
    pub label: String,
    /// MOD category tag.
    pub category: PatchProgressCategory,
    /// Current injection status (`pending`, `loaded`, or `error`).
    pub status: PatchProgressStatus,
    /// Optional error message when `status` is `Error`.
    pub error: Option<String>,
}

/// Live dedicated server monitor state streamed to the UI over `dh://server-state`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerMonitorStateDto {
    /// Current supervisor lifecycle phase.
    pub phase: ServerPhase,
    /// Active dedicated server OS process ID, if running.
    pub pid: Option<u32>,
    /// Currently active UDP port, if launched.
    pub active_port: Option<u16>,
    /// Upcoming UDP port scheduled during countdown, if any.
    pub next_port: Option<u16>,
    /// Whether UDP port alternation is enabled.
    pub switch_port_on_restart: bool,
    /// Configured UDP port pair `[primary, secondary]`.
    pub server_ports: [u16; 2],
    /// Whether the watchdog confirmed the server PID is listening on `active_port`.
    pub udp_confirmed: bool,
    /// 1-based monotonic round counter (`0` when idle).
    pub round: u32,
    /// Active UE4 map identifier, if any.
    pub map_id: Option<String>,
    /// Localized active map display label, if any.
    pub map_label: Option<String>,
    /// Total active MOD items (JS scripts + native OEP DLLs) in this round.
    pub active_mod_count: usize,
    /// Count of scripts/DLLs that have reported load completion so far.
    pub injected_count: usize,
    /// Total expected patch/DLL count for progress computation.
    pub total_patch_count: usize,
    /// Per-script injection status entries.
    pub patch_progress: Vec<PatchProgressItemDto>,
    /// Remaining restart countdown seconds when in `ServerPhase::Countdown`.
    pub countdown_seconds: Option<u64>,
    /// Filename of the current or most recent `patch_runtime_YYYYMMDD_HHMMSS.log`.
    pub current_patch_log_file: Option<String>,
    /// Most recent startup/injection error message, if any.
    pub last_error: Option<String>,
}

/// Numbered Admin Console log entry retained in the backend ring buffer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConsoleLogEntryDto {
    /// Monotonic unique log identifier.
    pub id: u64,
    /// Local wall-clock timestamp (`HH:MM:SS`).
    pub time: String,
    /// Localized category badge label.
    pub category: String,
    /// UI severity tone string.
    pub tone: String,
    /// Bounded ANSI-free detail string.
    pub detail: String,
}

/// Severity level for server supervisor lifecycle log entries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServerLogLevel {
    /// Informational supervisor log.
    Info,
    /// Success / completion log.
    Success,
    /// Non-fatal warning log.
    Warn,
    /// Error / failure log.
    Error,
}

/// Numbered server supervisor log entry retained in the backend ring buffer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerLogEntryDto {
    /// Monotonic unique log identifier.
    pub id: u64,
    /// Local wall-clock timestamp (`HH:MM:SS`).
    pub time: String,
    /// Log severity level.
    pub level: ServerLogLevel,
    /// Bounded UTF-8 safe log message.
    pub message: String,
}

/// Complete GUI hydration payload returned by `get_initial_state`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuiSnapshot {
    /// Current launcher semantic version string.
    pub app_version: String,
    /// Repository license URL.
    pub license_url: String,
    /// Official Japanese guide Wiki URL.
    pub wiki_url: String,
    /// Active persisted launcher configuration.
    pub config: AppConfig,
    /// String tag describing startup config load outcome.
    pub config_outcome: String,
    /// Optional localized startup notice banner for config creation/failure.
    pub config_notice: Option<String>,
    /// Whether the configured shipping server `.exe` currently exists.
    pub server_exe_exists: bool,
    /// Whether a legacy `frida.dll` was found alongside the server `.exe`.
    pub legacy_frida_dll_detected: bool,
    /// Current auto-restart watchdog toggle state.
    pub auto_restart_watchdog: bool,
    /// Full localized Admin Console preset catalog.
    pub console_catalog: AdminConsoleCatalogDto,
    /// Selectable Dread Hunger maps.
    pub maps: Vec<MapOptionDto>,
    /// Vanilla default match settings for reset buttons.
    pub default_match_settings: MatchSettingsDto,
    /// Always-on default server scripts.
    pub default_mods: Vec<DefaultModDto>,
    /// Client-required Content MODs.
    pub client_required_mods: Vec<ModOptionDto>,
    /// Practical server-only MODs (`1..=13`).
    pub practical_mods: Vec<ModOptionDto>,
    /// Fun/variant server-only MODs (`14..=22`).
    pub fun_mods: Vec<ModOptionDto>,
    /// Declared mutually exclusive MOD conflict pairs.
    pub conflict_pairs: Vec<ConflictPairDto>,
    /// Current in-memory UI draft state.
    pub ui_draft: UiSessionDraftDto,
    /// Live server monitor state snapshot.
    pub server_status: ServerMonitorStateDto,
    /// Buffered Admin Console logs.
    pub console_logs: Vec<ConsoleLogEntryDto>,
    /// Buffered server supervisor logs.
    pub server_logs: Vec<ServerLogEntryDto>,
}

/// Result payload returned after saving `launcher_config.json` from the GUI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigSaveResultDto {
    /// Normalized and persisted configuration.
    pub config: AppConfig,
    /// Persisted in-memory watchdog toggle state.
    pub auto_restart_watchdog: bool,
    /// Whether the saved shipping executable path exists on disk.
    pub server_exe_exists: bool,
    /// Whether a legacy `frida.dll` exists alongside the saved shipping executable.
    pub legacy_frida_dll_detected: bool,
}

/// Result payload returned after selecting a dedicated server executable via file picker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PickedFileDto {
    /// Portable normalized executable path (`./...` when under cwd).
    pub path: String,
    /// Extracted executable filename used as the monitored process name.
    pub process_name: String,
    /// Whether the picked path exists as a regular file.
    pub exists: bool,
}

/// Launch or next-round plan update request submitted from the frontend UI.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchServerRequestDto {
    /// Target UE4 persistent map identifier.
    pub map_id: String,
    /// Requested match rule settings.
    pub settings: MatchSettingsDto,
    /// Selected 1-based client-required Content MOD numbers.
    pub selected_content_numbers: Vec<u32>,
    /// Selected 1-based server-only MOD numbers.
    pub selected_option_numbers: Vec<u32>,
    /// Whether the supervisor should automatically restart on match exit.
    pub auto_restart_watchdog: bool,
}

/// Control messages sent from Tauri commands to the active supervisor task.
#[derive(Debug, Clone)]
pub enum ServerControlCommand {
    /// Terminate the current match (or skip countdown) and start the next round immediately.
    RestartNow,
    /// Abort the post-match restart countdown so the user can edit settings.
    CancelCountdownForReconfigure,
    /// Swap in a new [`LaunchPlan`] for subsequent rounds.
    UpdateNextPlan(LaunchPlan),
}

/// Handle representing a running GUI server supervisor task.
pub struct ActiveSupervisorHandle {
    /// Cooperative cancellation token for shutting down the supervisor loop.
    pub cancel: CancellationToken,
    /// Control channel for live restart/reconfigure/plan-update commands.
    pub cmd_tx: mpsc::UnboundedSender<ServerControlCommand>,
    /// Tokio task join handle for awaiting graceful termination.
    pub task: JoinHandle<()>,
}

/// Synchronously locked shared GUI data owned by [`GuiAppState`].
pub struct GuiSharedData {
    /// Active launcher configuration.
    pub config: AppConfig,
    /// Startup configuration load outcome.
    pub config_outcome: ConfigLoadOutcome,
    /// Reload-resilient UI session draft.
    pub ui_draft: UiSessionDraftDto,
    /// Live dedicated server monitor state.
    pub server_status: ServerMonitorStateDto,
    /// Bounded ring buffer of Admin Console logs.
    pub console_logs: VecDeque<ConsoleLogEntryDto>,
    /// Bounded ring buffer of server supervisor logs.
    pub server_logs: VecDeque<ServerLogEntryDto>,
    /// Monotonic counter assigning unique IDs to log entries.
    pub next_log_id: u64,
}

/// Top-level Tauri managed application state shared across commands and supervisor tasks.
#[derive(Clone)]
pub struct GuiAppState {
    /// Synchronously guarded UI/config/log/status state.
    pub shared: Arc<Mutex<GuiSharedData>>,
    /// Asynchronously guarded slot holding the currently active supervisor task handle.
    pub supervisor_handle: Arc<AsyncMutex<Option<ActiveSupervisorHandle>>>,
    /// Most recently checked GitHub Releases (official + pre-release) ready for user-selected self-update.
    pub pending_update: Arc<Mutex<Option<UpdateCheckResult>>>,
    /// Cancellation flag slot for an in-flight launcher self-update.
    pub update_cancel: Arc<Mutex<Option<Arc<AtomicBool>>>>,
}

/// RAII guard clearing the active self-update cancellation handle upon exit or error.
pub struct ActiveServerUpdateSlotGuard {
    /// Shared self-update cancellation slot cleared on drop.
    pub(crate) slot: Arc<Mutex<Option<Arc<AtomicBool>>>>,
}
