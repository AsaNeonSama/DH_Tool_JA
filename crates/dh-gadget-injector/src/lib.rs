//! Reusable Frida Gadget 17.27.4 and multi-DLL early OEP injection runtime with
//! separated `RW`/`RX` remote pages, NTFS hard-link caching, Frida 16->17 compatibility
//! prelude, and authenticated loopback NDJSON log/handshake streaming.

pub mod cache;
pub mod consts;
pub mod error;
pub mod log_channel;
pub mod oep_inject;
pub mod prelude;
pub mod session;
pub mod structs;

pub use cache::{default_cache_candidates, sweep_default_stale_run_dirs, sweep_stale_run_dirs};
pub use consts::cache::{FRIDA_GADGET_SHA256, FRIDA_GADGET_VERSION};
pub use consts::oep_inject::{MAX_DLL_PATH_UTF16_LEN, MAX_INJECT_DLLS};
pub use consts::prelude::WINDOWS_NATIVE_FUNCTION_PRELUDE;
pub use log_channel::start_log_server;
pub use oep_inject::ProcessInjector;
pub use prelude::{build_bundle_js, preprocess_mod_source};
pub use session::{spawn_and_inject, spawn_and_inject_with_cancel};
pub use structs::{
    ActiveInjectionSession, BundleBuildParams, DllEventCallback, DllInjectionEvent, DllLoadResult,
    EventCallback, GadgetCache, InitHandshakeOutcome, InjectLaunchRequest, InjectedStubInfo,
    InjectorError, InjectorEvent, LogLevel, LogServerHandle, MultiDllStubHeader,
    MultiDllStubPayload, OepStubInjector, PatchMod, Result, RoundTempDir, StubProgress,
};
