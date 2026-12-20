//! Windows Job Object wrapper for deterministic child-tree cleanup.
//!
//! Equivalent to Unix `process_group(0)` + `killpg`: assigns a spawned process
//! to an anonymous Job Object configured with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`
//! so cancelling, timing out, or dropping always terminates the entire child
//! tree (`npx.cmd -> cmd.exe -> node.exe -> git.exe`).

use std::io;
use std::mem::{MaybeUninit, size_of};
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_BASIC_ACCOUNTING_INFORMATION, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JobObjectBasicAccountingInformation, JobObjectExtendedLimitInformation,
    QueryInformationJobObject, SetInformationJobObject, TerminateJobObject,
};
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_SET_QUOTA, PROCESS_TERMINATE,
};

pub(crate) struct JobHandle(HANDLE);

// SAFETY: Win32 Job Object handles are kernel objects safe to transfer/use across threads.
unsafe impl Send for JobHandle {}
unsafe impl Sync for JobHandle {}

impl JobHandle {
    pub(crate) fn new() -> io::Result<Self> {
        // SAFETY: creating an anonymous job object with default security.
        let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: handle is valid and info matches JobObjectExtendedLimitInformation.
        let ok = unsafe {
            SetInformationJobObject(
                handle,
                JobObjectExtendedLimitInformation,
                (&raw const info).cast(),
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        };
        if ok == 0 {
            let err = io::Error::last_os_error();
            unsafe {
                CloseHandle(handle);
            }
            return Err(err);
        }
        Ok(Self(handle))
    }

    pub(crate) fn assign_pid(&self, pid: u32) -> io::Result<()> {
        // SAFETY: opening target child process with minimal rights for job assignment.
        let process = unsafe { OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, 0, pid) };
        if process.is_null() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: both handles are valid kernel handles.
        let ok = unsafe { AssignProcessToJobObject(self.0, process) };
        let err = io::Error::last_os_error();
        unsafe {
            CloseHandle(process);
        }
        if ok == 0 {
            return Err(err);
        }
        Ok(())
    }

    pub(crate) fn terminate(&self) {
        // SAFETY: self.0 is a valid job object handle.
        unsafe {
            TerminateJobObject(self.0, 1);
        }
    }

    pub(crate) fn has_active_processes(&self) -> bool {
        let mut info = MaybeUninit::<JOBOBJECT_BASIC_ACCOUNTING_INFORMATION>::zeroed();
        // SAFETY: self.0 is a valid job object handle and info matches the class.
        let ok = unsafe {
            QueryInformationJobObject(
                self.0,
                JobObjectBasicAccountingInformation,
                info.as_mut_ptr().cast(),
                size_of::<JOBOBJECT_BASIC_ACCOUNTING_INFORMATION>() as u32,
                null_mut(),
            )
        };
        if ok == 0 {
            return false;
        }
        // SAFETY: QueryInformationJobObject succeeded and initialized info.
        let info = unsafe { info.assume_init() };
        info.ActiveProcesses > 0
    }
}

impl Drop for JobHandle {
    fn drop(&mut self) {
        self.terminate();
        // SAFETY: self.0 is owned exclusively by this struct and closed once.
        unsafe {
            CloseHandle(self.0);
        }
    }
}
