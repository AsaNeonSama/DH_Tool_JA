use serde::{Deserialize, Serialize};

/// Response returned by executable auto-detection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoDetectResponse {
    /// Normalized display path of the detected client executable, if found.
    pub found: Option<String>,
    /// Total candidate locations probed during detection.
    pub checked_count: usize,
}
