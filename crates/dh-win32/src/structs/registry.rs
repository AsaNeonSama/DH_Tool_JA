//! Windows Registry root hive selector types.

/// Predefined Windows Registry root hives supported by [`crate::registry`] read helpers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegRoot {
    /// `HKEY_CURRENT_USER` (`HKCU`).
    CurrentUser,
    /// `HKEY_LOCAL_MACHINE` (`HKLM`).
    LocalMachine,
}
