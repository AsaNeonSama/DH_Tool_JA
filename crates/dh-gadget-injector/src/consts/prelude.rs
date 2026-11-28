/// Windows `NativeFunction` prelude ensuring every native call defaults to
/// `{ exceptions: "propagate" }` so benign UE4 `UE_LOG` (`OutputDebugStringW`
/// `0x4001000A`) never triggers Frida's default VEH abort (`Error: system error`).
pub const WINDOWS_NATIVE_FUNCTION_PRELUDE: &str = include_str!("assets/ネイティブ関数前処理.js");

/// Embedded Frida 16 -> 17 compatibility shim, loopback NDJSON log channel,
/// and isolated per-MOD execution loop.
pub(crate) const BUNDLE_RUNTIME_TEMPLATE: &str = include_str!("assets/バンドル実行基盤.js");

/// Extra buffer preallocation overhead for wrapper code around serialized MOD sources.
pub(crate) const BUNDLE_CAPACITY_OVERHEAD: usize = 8192;
