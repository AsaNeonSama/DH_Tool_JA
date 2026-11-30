//! Embedded JavaScript prelude, runtime template, and JS bundle bridging constants.

/// Windows `NativeFunction` prelude ensuring every native call defaults to
/// `{ exceptions: "propagate" }` so benign UE4 `UE_LOG` (`OutputDebugStringW`
/// `0x4001000A`) never triggers Frida's default VEH abort (`Error: system error`).
pub const WINDOWS_NATIVE_FUNCTION_PRELUDE: &str = include_str!("assets/ネイティブ関数前処理.js");

/// Embedded Frida 16 -> 17 compatibility shim, loopback NDJSON log channel,
/// and isolated per-MOD execution loop.
pub(crate) const BUNDLE_RUNTIME_TEMPLATE: &str = include_str!("assets/バンドル実行基盤.js");

/// IIFE wrapper prefix opened before injecting per-session runtime bindings into `bundle.js`.
pub(crate) const BUNDLE_IIFE_OPEN: &str = "(function() {\n";
/// JS binding prefix injecting the ephemeral loopback NDJSON log server port.
pub(crate) const BUNDLE_VAR_LOG_PORT_PREFIX: &str = "  var __LOG_PORT = ";
/// JS binding prefix injecting the 128-bit session authentication nonce literal.
pub(crate) const BUNDLE_VAR_SESSION_NONCE_PREFIX: &str = "  var __SESSION_NONCE = ";
/// JS binding prefix injecting the fallback patch log path literal.
pub(crate) const BUNDLE_VAR_PATCH_LOG_PATH_PREFIX: &str = "  var __PATCH_LOG_PATH = ";
/// JS binding prefix injecting the serialized MOD descriptor array literal.
pub(crate) const BUNDLE_VAR_MODS_PREFIX: &str = "  var __MODS = ";
/// JS statement terminator appended after each injected session variable declaration.
pub(crate) const BUNDLE_VAR_STMT_SUFFIX: &str = ";\n";
/// IIFE wrapper suffix closing the per-session `bundle.js` scope.
pub(crate) const BUNDLE_IIFE_CLOSE: &str = "})();\n";

/// Extra buffer preallocation overhead for wrapper code around serialized MOD sources.
pub(crate) const BUNDLE_CAPACITY_OVERHEAD: usize = 8192;
