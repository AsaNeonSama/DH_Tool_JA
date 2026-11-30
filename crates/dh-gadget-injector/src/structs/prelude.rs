//! Bundle assembly parameter and JSON serialization structs for Frida Gadget scripts.

use std::collections::HashMap;
use std::path::Path;

use serde::Serialize;

use crate::structs::session::PatchMod;

/// JSON-serialized MOD descriptor embedded into `bundle.js`'s `__MODS` array.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SerializedMod<'a> {
    /// Stable MOD identifier string.
    pub(crate) id: &'a str,
    /// Display filename attached to runtime logs and `MOD_OK`/`INIT_ERR` events.
    pub(crate) file_name: &'a str,
    /// Preprocessed JavaScript source code (BOM stripped, tokens substituted).
    pub(crate) source: String,
}

/// Parameters required to assemble a single-round `bundle.js` script.
pub struct BundleBuildParams<'a> {
    /// Ordered slice of MOD scripts to execute inside isolated function scopes.
    pub mods: &'a [PatchMod],
    /// Placeholder-to-replacement string map substituted into each MOD source.
    pub tokens: &'a HashMap<String, String>,
    /// Ephemeral `127.0.0.1` loopback TCP port of the active NDJSON log server.
    pub log_port: u16,
    /// 32-character lowercase hex session authentication nonce.
    pub session_nonce: &'a str,
    /// Fallback log file path used if the loopback TCP channel cannot be reached.
    pub patch_log_path: &'a Path,
}
