//! Win32 Job Object RAII struct definition.

use crate::structs::process::OwnedHandle;

/// RAII wrapper around an anonymous Win32 Job Object configured with
/// `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`.
///
/// Closing or dropping this `JobObject` (or exiting/crashing the parent process)
/// instructs the Windows kernel to immediately terminate all assigned processes.
#[derive(Debug)]
pub struct JobObject {
    /// Owned Win32 Job Object kernel handle closed automatically on drop.
    pub(crate) handle: OwnedHandle,
}
