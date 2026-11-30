//! Anonymous Win32 Job Object management with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`.

use std::ffi::c_void;
use std::mem::size_of;

use windows::core::PCWSTR;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
    SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};

use crate::error::{from_windows_err, validate_raw_handle, Result, Win32Error};
use crate::process::SpawnedProcess;
use crate::structs::process::OwnedHandle;

pub use crate::structs::job::JobObject;

// SAFETY: Win32 Job Object kernel handles are safe to transfer across threads.
unsafe impl Send for JobObject {}
// SAFETY: Win32 Job Object kernel handles can be queried/assigned concurrently from multiple threads.
unsafe impl Sync for JobObject {}

impl JobObject {
    /// Creates an anonymous Win32 Job Object with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`.
    pub fn new_kill_on_close() -> Result<Self> {
        // SAFETY: Passing `None` security attributes and `PCWSTR::null()` creates a new anonymous Job Object handle.
        let raw_handle: HANDLE = unsafe { CreateJobObjectW(None, PCWSTR::null()) }
            .map_err(|e: windows::core::Error| from_windows_err("CreateJobObjectW", &e))?;
        let owned: OwnedHandle = OwnedHandle(raw_handle);
        if !owned.is_valid() {
            return Err(Win32Error::InvalidArgument(
                "CreateJobObjectW returned an invalid handle".to_string(),
            ));
        }

        // Wrap immediately so `OwnedHandle::drop` guarantees `CloseHandle` on any subsequent failure.
        let job: Self = Self { handle: owned };

        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION =
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;

        let info_len: u32 = u32::try_from(size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>())
            .map_err(|_: std::num::TryFromIntError| {
                Win32Error::InvalidArgument(
                    "JOBOBJECT_EXTENDED_LIMIT_INFORMATION size exceeds u32".to_string(),
                )
            })?;

        // SAFETY: `job.handle.raw()` is a valid Job Object and `&raw const info` points to an initialized
        // `JOBOBJECT_EXTENDED_LIMIT_INFORMATION` of length `info_len`.
        unsafe {
            SetInformationJobObject(
                job.handle.raw(),
                JobObjectExtendedLimitInformation,
                (&raw const info).cast::<c_void>(),
                info_len,
            )
        }
        .map_err(|err: windows::core::Error| from_windows_err("SetInformationJobObject", &err))?;

        Ok(job)
    }

    /// Assigns a process handle (raw `HANDLE` cast to `isize`) to this Job Object.
    pub fn assign_raw_handle(&self, process_handle: isize) -> Result<()> {
        let target: HANDLE = validate_raw_handle(process_handle)?;
        // SAFETY: `self.handle.raw()` is a live Job Object and `target` is a validated Win32 process handle.
        unsafe { AssignProcessToJobObject(self.handle.raw(), target) }
            .map_err(|e: windows::core::Error| from_windows_err("AssignProcessToJobObject", &e))
    }

    /// Assigns a [`SpawnedProcess`] directly using its owned process handle.
    pub fn assign_process(&self, process: &SpawnedProcess) -> Result<()> {
        self.assign_raw_handle(process.process_handle_raw())
    }
}
