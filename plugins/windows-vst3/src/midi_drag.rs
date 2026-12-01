//! Deferred Windows Shell file drag. OLE must run outside egui's borrowed frame callback.
use std::path::Path;

#[cfg(windows)]
mod win {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    use std::path::PathBuf;
    use std::ptr::null_mut;
    use std::sync::{Arc, Mutex, OnceLock};

    type ResultSlot = Arc<Mutex<Option<Result<bool, String>>>>;
    type Subclass = unsafe extern "system" fn(isize, u32, usize, isize, usize, usize) -> isize;
    #[repr(C)]
    struct Guid {
        a: u32,
        b: u16,
        c: u16,
        d: [u8; 8],
    }
    const DATA_OBJECT: Guid = Guid {
        a: 0x10e,
        b: 0,
        c: 0,
        d: [0xc0, 0, 0, 0, 0, 0, 0, 0x46],
    };
    const SHELL_ITEM: Guid = Guid {
        a: 0x43826d1e,
        b: 0xe718,
        c: 0x42ee,
        d: [0xbc, 0x55, 0xa1, 0xe2, 0x61, 0xc3, 0x7b, 0xfe],
    };
    const DATA_HANDLER: Guid = Guid {
        a: 0xb8c0bd9f,
        b: 0xed24,
        c: 0x455c,
        d: [0x83, 0xe6, 0xd5, 0x39, 0x0c, 0x4f, 0xe8, 0xc4],
    };
    #[link(name = "ole32")]
    unsafe extern "system" {
        fn OleInitialize(reserved: *mut c_void) -> i32;
        fn OleUninitialize();
    }
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SHCreateItemFromParsingName(
            name: *const u16,
            context: *mut c_void,
            iid: *const Guid,
            object: *mut *mut c_void,
        ) -> i32;
        fn SHDoDragDrop(
            hwnd: isize,
            object: *mut c_void,
            source: *mut c_void,
            allowed: u32,
            effect: *mut u32,
        ) -> i32;
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetCapture() -> isize;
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
    fn message() -> u32 {
        static MESSAGE: OnceLock<u32> = OnceLock::new();
        *MESSAGE.get_or_init(|| {
            let name: Vec<_> = "AcidRecall.MidiFileDrag.1\0".encode_utf16().collect();
            unsafe { RegisterWindowMessageW(name.as_ptr()) }
        })
    }
    struct Ole;
    impl Drop for Ole {
        fn drop(&mut self) {
            unsafe {
                OleUninitialize();
            }
        }
    }
    struct Object(*mut c_void);
    impl Drop for Object {
        fn drop(&mut self) {
            // All COM interfaces begin with QueryInterface, AddRef and Release.
            unsafe {
                let vtable = *(self.0 as *const *const usize);
                let release: unsafe extern "system" fn(*mut c_void) -> u32 =
                    std::mem::transmute(*vtable.add(2));
                release(self.0);
            }
        }
    }
    fn prepare(path: &std::path::Path) -> Result<(Ole, Object), String> {
        unsafe {
            let hr = OleInitialize(null_mut());
            if hr < 0 {
                return Err(format!("OLE initialization failed: {hr:#x}"));
            }
            let ole = Ole;
            let name: Vec<_> = path.as_os_str().encode_wide().chain(Some(0)).collect();
            let mut item = null_mut();
            let hr = SHCreateItemFromParsingName(name.as_ptr(), null_mut(), &SHELL_ITEM, &mut item);
            if hr < 0 {
                return Err(format!("Cannot prepare MIDI file: {hr:#x}"));
            }
            let item = Object(item);
            let vtable = *(item.0 as *const *const usize);
            let bind: unsafe extern "system" fn(
                *mut c_void,
                *mut c_void,
                *const Guid,
                *const Guid,
                *mut *mut c_void,
            ) -> i32 = std::mem::transmute(*vtable.add(3));
            let mut object = null_mut();
            let hr = bind(item.0, null_mut(), &DATA_HANDLER, &DATA_OBJECT, &mut object);
            if hr < 0 {
                return Err(format!("Cannot create MIDI drag: {hr:#x}"));
            }
            Ok((ole, Object(object)))
        }
    }
    fn drag(path: &std::path::Path, hwnd: isize) -> Result<bool, String> {
        let (_ole, object) = prepare(path)?;
        let mut effect = 0;
        let hr = unsafe { SHDoDragDrop(hwnd, object.0, null_mut(), 1, &mut effect) };
        if hr < 0 {
            Err(format!("MIDI drag failed: {hr:#x}"))
        } else {
            Ok(effect & 1 != 0)
        }
    }
    struct Request {
        path: PathBuf,
        result: ResultSlot,
    }
    pub struct Pending {
        hwnd: isize,
        result: ResultSlot,
        data: usize,
    }
    impl Pending {
        pub fn result(&self) -> Option<Result<bool, String>> {
            self.result.lock().ok()?.take()
        }
    }
    impl Drop for Pending {
        fn drop(&mut self) {
            // Cancel a queued drag if the editor is closed before the posted message arrives.
            unsafe {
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
        if msg == message() || msg == 0x82 {
            // Remove before entering OLE's nested event loop: no borrowed egui state survives.
            unsafe {
                RemoveWindowSubclass(hwnd, dispatch, id);
            }
            let request = unsafe { Box::from_raw(data as *mut Request) };
            let result = if msg == 0x82 {
                Ok(false)
            } else {
                drag(&request.path, hwnd)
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
        if hwnd == 0 || message() == 0 {
            return Err("Hold the left mouse button to drag.".into());
        }
        let result = Arc::new(Mutex::new(None));
        let request = Box::new(Request {
            path: path.to_owned(),
            result: result.clone(),
        });
        let data = Box::into_raw(request) as usize;
        if unsafe { SetWindowSubclass(hwnd, dispatch, dispatch as *const () as usize, data) } == 0 {
            unsafe {
                drop(Box::from_raw(data as *mut Request));
            }
            return Err("Cannot start a drag from this host window.".into());
        }
        let pending = Pending { hwnd, result, data };
        if unsafe { PostMessageW(hwnd, message(), 0, 0) } == 0 {
            return Err("Cannot queue MIDI drag.".into());
        }
        Ok(pending)
    }
    #[cfg(test)]
    mod tests {
        use super::*;
        #[test]
        fn shell_can_prepare_a_unicode_midi_path() {
            let file =
                std::env::temp_dir().join(format!("acid-recall-\u{e9}-{}.mid", std::process::id()));
            std::fs::write(&file, crate::midi_generator::midi(&[], 16)).unwrap();
            let object = prepare(&file).unwrap();
            #[repr(C)]
            struct Format {
                format: u16,
                device: *mut c_void,
                aspect: u32,
                index: i32,
                medium: u32,
            }
            let format = Format {
                format: 15,
                device: null_mut(),
                aspect: 1,
                index: -1,
                medium: 1,
            };
            unsafe {
                let vtable = *(object.1.0 as *const *const usize);
                let query: unsafe extern "system" fn(*mut c_void, *const Format) -> i32 =
                    std::mem::transmute(*vtable.add(5));
                assert_eq!(
                    query(object.1.0, &format),
                    0,
                    "Shell must offer CF_HDROP files"
                );
            }
            drop(object.1);
            drop(object.0);
            std::fs::remove_file(file).unwrap();
        }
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
