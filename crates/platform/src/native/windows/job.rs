//! The engine child belongs to the app: no console window of its own, and it dies with the app, however that ends.

use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::os::windows::process::CommandExt;
use std::process::{Child, Command};

use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation, SetInformationJobObject,
};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;
use windows::core::PCWSTR;

/// Starts the program without a console window beside the app.
pub fn without_console(command: &mut Command) {
    command.creation_flags(CREATE_NO_WINDOW.0);
}

/// Windows ends every process of a job when the last handle to it closes, which the death of the app does too.
pub struct Job {
    _handle: OwnedHandle,
}

impl Job {
    /// Puts `child` into a job of its own.
    pub fn around(child: &Child) -> windows::core::Result<Self> {
        // SAFETY: no attributes and no name; the handle that comes back is ours alone, and `OwnedHandle` closes it
        let handle = unsafe { OwnedHandle::from_raw_handle(CreateJobObjectW(None, PCWSTR::null())?.0) };
        let job = HANDLE(handle.as_raw_handle());
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let size = u32::try_from(size_of_val(&limits)).unwrap_or(0);
        // The limit comes first: a child in a job without it would outlive the app
        // SAFETY: `limits` is the structure this class names, and `size` is its size
        unsafe { SetInformationJobObject(job, JobObjectExtendedLimitInformation, (&raw const limits).cast(), size)? };
        // SAFETY: both handles are open: `child` is borrowed, and the job is ours
        unsafe { AssignProcessToJobObject(job, HANDLE(child.as_raw_handle()))? };
        Ok(Self { _handle: handle })
    }
}
