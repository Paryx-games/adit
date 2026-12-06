//! A Windows job object so server processes cannot outlive the panel and hold world locks.

#[cfg(windows)]
mod imp {
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::*;

    pub struct Job(HANDLE);

    // the handle is only ever passed to thread safe kernel calls
    unsafe impl Send for Job {}
    unsafe impl Sync for Job {}

    impl Job {
        pub fn new() -> Self {
            unsafe {
                let handle = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                if !handle.is_null() {
                    let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
                    info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                    SetInformationJobObject(
                        handle,
                        JobObjectExtendedLimitInformation,
                        &info as *const _ as *const _,
                        std::mem::size_of_val(&info) as u32,
                    );
                }
                Job(handle)
            }
        }

        pub fn adopt(&self, child: &tokio::process::Child) {
            if let Some(process) = child.raw_handle() {
                if !self.0.is_null() {
                    unsafe {
                        AssignProcessToJobObject(self.0, process as HANDLE);
                    }
                }
            }
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    CloseHandle(self.0);
                }
            }
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub struct Job;
    impl Job {
        pub fn new() -> Self {
            Job
        }
        pub fn adopt(&self, _: &tokio::process::Child) {}
    }
}

pub use imp::Job;
