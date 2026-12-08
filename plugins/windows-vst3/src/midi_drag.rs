//! Deferred Windows OLE file drag. No egui borrow survives into the modal OLE loop.
use std::path::Path;

#[cfg(windows)]
mod win {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex, OnceLock};

    type ResultSlot = Arc<Mutex<Option<Result<bool, String>>>>;
    type Subclass = unsafe extern "system" fn(isize, u32, usize, isize, usize, usize) -> isize;
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetCapture() -> isize;
        fn GetWindowThreadProcessId(hwnd: isize, process: *mut u32) -> u32;
        fn GetAsyncKeyState(key: i32) -> i16;
        fn ReleaseCapture() -> i32;
        fn IsWindow(hwnd: isize) -> i32;
        fn RegisterWindowMessageW(name: *const u16) -> u32;
        fn PostMessageW(hwnd: isize, message: u32, wparam: usize, lparam: isize) -> i32;
    }
    #[link(name = "comctl32")]
    unsafe extern "system" {
        fn SetWindowSubclass(hwnd: isize, callback: Subclass, id: usize, data: usize) -> i32;
        fn RemoveWindowSubclass(hwnd: isize, callback: Subclass, id: usize) -> i32;
        fn GetWindowSubclass(hwnd: isize, callback: Subclass, id: usize, data: *mut usize) -> i32;
        fn DefSubclassProc(hwnd: isize, message: u32, wparam: usize, lparam: isize) -> isize;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThreadId() -> u32;
    }
    fn message() -> u32 {
        static MESSAGE: OnceLock<u32> = OnceLock::new();
        *MESSAGE.get_or_init(|| {
            let name: Vec<_> = "AcidRecall.MidiFileDrag.1\0".encode_utf16().collect();
            unsafe { RegisterWindowMessageW(name.as_ptr()) }
        })
    }
    struct Request {
        path: PathBuf,
        result: ResultSlot,
        cancel: Arc<AtomicBool>,
    }
    pub struct Pending {
        hwnd: isize,
        result: ResultSlot,
        data: usize,
        cancel: Arc<AtomicBool>,
    }
    impl Pending {
        pub fn result(&self) -> Option<Result<bool, String>> {
            self.result.lock().ok()?.take()
        }
    }
    impl Drop for Pending {
        fn drop(&mut self) {
            self.cancel.store(true, Ordering::Release);
            // Cancel a queued drag if the editor is closed before the posted message arrives.
            unsafe {
                if GetWindowThreadProcessId(self.hwnd, std::ptr::null_mut()) != GetCurrentThreadId()
                {
                    return;
                }
                let mut data = 0;
                let id = dispatch as *const () as usize;
                if GetWindowSubclass(self.hwnd, dispatch, id, &mut data) != 0 && data == self.data {
                    RemoveWindowSubclass(self.hwnd, dispatch, id);
                    drop(Box::from_raw(data as *mut Request));
                }
            }
        }
    }
    unsafe extern "system" fn dispatch(
        hwnd: isize,
        msg: u32,
        wp: usize,
        lp: isize,
        id: usize,
        data: usize,
    ) -> isize {
        // Ignore an obsolete posted request if a window handle was reused.
        if msg == message() && wp != data {
            return unsafe { DefSubclassProc(hwnd, msg, wp, lp) };
        }
        if msg == message() || msg == 0x82 {
            // Remove before entering OLE's nested event loop: no borrowed egui state survives.
            unsafe {
                RemoveWindowSubclass(hwnd, dispatch, id);
            }
            let request = unsafe { Box::from_raw(data as *mut Request) };
            let result = if msg == 0x82
                || unsafe { GetAsyncKeyState(1) } >= 0
                || request.cancel.load(Ordering::Acquire)
            {
                Ok(false)
            } else {
                unsafe {
                    ReleaseCapture();
                }
                crate::drag_data::drag(&request.path, hwnd, request.cancel.clone())
            };
            if let Ok(mut slot) = request.result.lock() {
                *slot = Some(result);
            }
            if msg != 0x82 {
                // OLE consumes button-up. Deliver it to baseview so its pointer state is released.
                if unsafe { IsWindow(hwnd) } != 0 {
                    unsafe {
                        PostMessageW(hwnd, 0x202, 0, 0);
                    }
                }
                return 0;
            }
        }
        unsafe { DefSubclassProc(hwnd, msg, wp, lp) }
    }
    pub fn start(path: &std::path::Path) -> Result<Pending, String> {
        // baseview captures the plugin's own child window on the initiating mouse-down.
        let hwnd = unsafe { GetCapture() };
        if hwnd == 0
            || message() == 0
            || unsafe {
                GetWindowThreadProcessId(hwnd, std::ptr::null_mut()) != GetCurrentThreadId()
            }
        {
            return Err("Hold the left mouse button to drag.".into());
        }
        let result = Arc::new(Mutex::new(None));
        let cancel = Arc::new(AtomicBool::new(false));
        let request = Box::new(Request {
            path: path.to_owned(),
            result: result.clone(),
            cancel: cancel.clone(),
        });
        let data = Box::into_raw(request) as usize;
        if unsafe { SetWindowSubclass(hwnd, dispatch, dispatch as *const () as usize, data) } == 0 {
            unsafe {
                drop(Box::from_raw(data as *mut Request));
            }
            return Err("Cannot start a drag from this host window.".into());
        }
        let pending = Pending {
            hwnd,
            result,
            data,
            cancel,
        };
        if unsafe { PostMessageW(hwnd, message(), data, 0) } == 0 {
            return Err("Cannot queue MIDI drag.".into());
        }
        Ok(pending)
    }
}

#[cfg(windows)]
pub use win::Pending;
#[cfg(windows)]
pub fn start(path: &Path) -> Result<Pending, String> {
    win::start(path)
}
#[cfg(not(windows))]
pub struct Pending;
#[cfg(not(windows))]
impl Pending {
    pub fn result(&self) -> Option<Result<bool, String>> {
        None
    }
}
#[cfg(not(windows))]
pub fn start(_: &Path) -> Result<Pending, String> {
    Err("Native MIDI drag is currently available on Windows.".into())
}
