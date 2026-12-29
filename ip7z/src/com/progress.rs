use super::{ffi::Z7IGroups, win_ffi::HRESULT};
use std::{ops::ControlFlow, sync::Mutex};

use windows_core::{IUnknown, implement, interface};

#[derive(Clone, Copy, Default)]
pub struct ProgressStatus {
    pub completed: u64,
    pub total: u64,
}

pub type ProgressFn = Box<dyn FnMut(ProgressStatus) -> ControlFlow<()> + Send>;

#[interface(Z7IGroups::IProgress.iface_iid(0x5))]
pub unsafe trait IProgress: IUnknown {
    pub fn SetTotal(&self, total: u64) -> HRESULT;
    pub fn SetCompleted(&self, complete_value: *const u64) -> HRESULT;
}

#[derive(Default)]
#[implement(IProgress)]
pub struct Progress {
    status: Mutex<ProgressStatus>,
    on_progress: Option<Mutex<ProgressFn>>,
}

impl Progress {
    pub fn new(on_progress: Option<ProgressFn>) -> Self {
        Self {
            //7zip will call SetTotal
            status: Mutex::new(ProgressStatus { completed: 0, total: 0 }),
            on_progress: on_progress.map(Mutex::new),
        }
    }

    pub fn set_total(&self, total: u64) -> HRESULT {
        let mut s = self.status.lock().unwrap();
        s.total = total;
        self.report(*s)
    }

    pub fn set_completed(&self, completed: *const u64) -> HRESULT {
        match unsafe { completed.as_ref() } {
            Some(&completed) => {
                let mut s = self.status.lock().unwrap();
                s.completed = completed;
                self.report(*s)
            },
            None => HRESULT::S_OK,
        }
    }

    fn report(&self, status: ProgressStatus) -> HRESULT {
        if let Some(f) = &self.on_progress {
            if (f.lock().unwrap())(status).is_break() {
                return HRESULT::E_ABORT;
            }
        }
        HRESULT::S_OK
    }
}

impl IProgress_Impl for Progress_Impl {
    unsafe fn SetTotal(&self, total: u64) -> HRESULT {
        self.set_total(total)
    }

    unsafe fn SetCompleted(&self, completed: *const u64) -> HRESULT {
        self.set_completed(completed)
    }
}
