//! Minimal OLE CF_HDROP data source. No Shell namespace objects or drag-image helpers.
//! All COM objects are created/released on the UI STA; targets may retain IDataObject.
#![cfg(windows)]
use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::ptr::{copy_nonoverlapping, null_mut};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

#[repr(C)]
#[derive(Clone, Copy, PartialEq)]
struct Guid(u32, u16, u16, [u8; 8]);
const fn iid(n: u32) -> Guid {
    Guid(n, 0, 0, [0xc0, 0, 0, 0, 0, 0, 0, 0x46])
}
const POINTER: i32 = 0x80004003u32 as i32;
const FORMAT_ERROR: i32 = 0x80040064u32 as i32;
const NOT_IMPL: i32 = 0x80004001u32 as i32;
const NO_ADVISE: i32 = 0x80040003u32 as i32;
#[repr(C)]
#[derive(Clone, Copy)]
struct Format {
    format: u16,
    device: *mut c_void,
    aspect: u32,
    index: i32,
    medium: u32,
}
fn format() -> Format {
    Format {
        format: 15,
        device: null_mut(),
        aspect: 1,
        index: -1,
        medium: 1,
    }
}
#[repr(C)]
struct Medium {
    medium: u32,
    handle: *mut c_void,
    owner: *mut c_void,
}
#[repr(C)]
struct Unknown {
    query: unsafe extern "system" fn(*mut Node, *const Guid, *mut *mut c_void) -> i32,
    add: unsafe extern "system" fn(*mut Node) -> u32,
    release: unsafe extern "system" fn(*mut Node) -> u32,
}
#[repr(C)]
struct DataTable {
    unknown: Unknown,
    get: unsafe extern "system" fn(*mut Node, *const Format, *mut Medium) -> i32,
    here: unsafe extern "system" fn(*mut Node, *const Format, *mut Medium) -> i32,
    query: unsafe extern "system" fn(*mut Node, *const Format) -> i32,
    canonical: unsafe extern "system" fn(*mut Node, *const Format, *mut Format) -> i32,
    set: unsafe extern "system" fn(*mut Node, *const Format, *const Medium, i32) -> i32,
    formats: unsafe extern "system" fn(*mut Node, u32, *mut *mut c_void) -> i32,
    advise: unsafe extern "system" fn(*mut Node, *const Format, u32, *mut c_void, *mut u32) -> i32,
    unadvise: unsafe extern "system" fn(*mut Node, u32) -> i32,
    enum_advise: unsafe extern "system" fn(*mut Node, *mut *mut c_void) -> i32,
}
#[repr(C)]
struct SourceTable {
    unknown: Unknown,
    query: unsafe extern "system" fn(*mut Node, i32, u32) -> i32,
    feedback: unsafe extern "system" fn(*mut Node, u32) -> i32,
}
#[repr(C)]
struct EnumTable {
    unknown: Unknown,
    next: unsafe extern "system" fn(*mut Node, u32, *mut Format, *mut u32) -> i32,
    skip: unsafe extern "system" fn(*mut Node, u32) -> i32,
    reset: unsafe extern "system" fn(*mut Node) -> i32,
    clone: unsafe extern "system" fn(*mut Node, *mut *mut c_void) -> i32,
}
const UNKNOWN: Unknown = Unknown {
    query,
    add,
    release,
};
static DATA: DataTable = DataTable {
    unknown: UNKNOWN,
    get,
    here,
    query: query_format,
    canonical,
    set,
    formats,
    advise,
    unadvise,
    enum_advise,
};
static SOURCE: SourceTable = SourceTable {
    unknown: UNKNOWN,
    query: continue_drag,
    feedback,
};
static ENUM: EnumTable = EnumTable {
    unknown: UNKNOWN,
    next,
    skip,
    reset,
    clone: clone_enum,
};
enum Payload {
    Data(Vec<u8>, Option<std::fs::File>),
    Source {
        cancel: Arc<AtomicBool>,
        hwnd: isize,
    },
    Formats(u32),
}
#[repr(C)]
struct Node {
    table: *const c_void,
    references: AtomicU32,
    id: Guid,
    payload: Payload,
}
fn node(table: *const c_void, id: Guid, payload: Payload) -> *mut Node {
    Box::into_raw(Box::new(Node {
        table,
        references: AtomicU32::new(1),
        id,
        payload,
    }))
}
unsafe extern "system" fn query(p: *mut Node, id: *const Guid, out: *mut *mut c_void) -> i32 {
    unsafe {
        if out.is_null() || id.is_null() {
            return POINTER;
        }
        *out = null_mut();
        if *id != iid(0) && *id != (*p).id {
            return 0x80004002u32 as i32;
        }
        add(p);
        *out = p.cast();
        0
    }
}
unsafe extern "system" fn add(p: *mut Node) -> u32 {
    unsafe { (*p).references.fetch_add(1, Ordering::Relaxed) + 1 }
}
unsafe extern "system" fn release(p: *mut Node) -> u32 {
    unsafe {
        let remaining = (*p).references.fetch_sub(1, Ordering::AcqRel) - 1;
        if remaining == 0 {
            drop(Box::from_raw(p));
        }
        remaining
    }
}
unsafe extern "system" fn query_format(_: *mut Node, f: *const Format) -> i32 {
    unsafe {
        if f.is_null() {
            return POINTER;
        }
        if (*f).format == 15 && (*f).aspect == 1 && (*f).index == -1 && (*f).medium & 1 != 0 {
            0
        } else {
            FORMAT_ERROR
        }
    }
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GlobalAlloc(flags: u32, bytes: usize) -> *mut c_void;
    fn GlobalLock(handle: *mut c_void) -> *mut c_void;
    fn GlobalUnlock(handle: *mut c_void) -> i32;
    fn GlobalFree(handle: *mut c_void) -> *mut c_void;
}
#[link(name = "user32")]
unsafe extern "system" {
    fn IsWindow(hwnd: isize) -> i32;
}
#[link(name = "ole32")]
unsafe extern "system" {
    fn OleInitialize(reserved: *mut c_void) -> i32;
    fn OleUninitialize();
    fn DoDragDrop(data: *mut c_void, source: *mut c_void, allowed: u32, effect: *mut u32) -> i32;
}
unsafe extern "system" fn get(p: *mut Node, f: *const Format, m: *mut Medium) -> i32 {
    unsafe {
        if m.is_null() {
            return POINTER;
        }
        *m = Medium {
            medium: 0,
            handle: null_mut(),
            owner: null_mut(),
        };
        let result = query_format(p, f);
        if result != 0 {
            return result;
        }
        let Payload::Data(bytes, _lease) = &(*p).payload else {
            return NOT_IMPL;
        };
        let memory = GlobalAlloc(0x42, bytes.len()); // GMEM_MOVEABLE | GMEM_ZEROINIT
        if memory.is_null() {
            return 0x8007000eu32 as i32;
        }
        let dest = GlobalLock(memory);
        if dest.is_null() {
            GlobalFree(memory);
            return 0x8007000eu32 as i32;
        }
        copy_nonoverlapping(bytes.as_ptr(), dest.cast(), bytes.len());
        GlobalUnlock(memory);
        *m = Medium {
            medium: 1,
            handle: memory,
            owner: null_mut(),
        };
        0 // Receiver owns this independent HGLOBAL through ReleaseStgMedium.
    }
}
unsafe extern "system" fn here(_: *mut Node, _: *const Format, _: *mut Medium) -> i32 {
    NOT_IMPL
}
unsafe extern "system" fn canonical(_: *mut Node, _: *const Format, out: *mut Format) -> i32 {
    if out.is_null() {
        return POINTER;
    }
    unsafe {
        (*out).device = null_mut();
    }
    0x40130 // DATA_S_SAMEFORMATETC
}
unsafe extern "system" fn set(_: *mut Node, _: *const Format, _: *const Medium, _: i32) -> i32 {
    NOT_IMPL
}
unsafe extern "system" fn advise(
    _: *mut Node,
    _: *const Format,
    _: u32,
    _: *mut c_void,
    _: *mut u32,
) -> i32 {
    NO_ADVISE
}
unsafe extern "system" fn unadvise(_: *mut Node, _: u32) -> i32 {
    NO_ADVISE
}
unsafe extern "system" fn enum_advise(_: *mut Node, out: *mut *mut c_void) -> i32 {
    if !out.is_null() {
        unsafe {
            *out = null_mut();
        }
    }
    NO_ADVISE
}
unsafe extern "system" fn formats(_: *mut Node, direction: u32, out: *mut *mut c_void) -> i32 {
    if out.is_null() {
        return POINTER;
    }
    unsafe {
        *out = null_mut();
    }
    if direction != 1 {
        return NOT_IMPL;
    }
    unsafe {
        *out = node(
            (&ENUM as *const EnumTable).cast(),
            iid(0x103),
            Payload::Formats(0),
        )
        .cast();
    }
    0
}
unsafe extern "system" fn next(
    p: *mut Node,
    count: u32,
    out: *mut Format,
    fetched: *mut u32,
) -> i32 {
    if out.is_null() || (fetched.is_null() && count != 1) {
        return POINTER;
    }
    unsafe {
        let Payload::Formats(cursor) = &mut (*p).payload else {
            return NOT_IMPL;
        };
        let n = u32::from(count > 0 && *cursor == 0);
        if n == 1 {
            *out = format();
            *cursor = 1;
        }
        if !fetched.is_null() {
            *fetched = n;
        }
        i32::from(n != count)
    }
}
unsafe extern "system" fn skip(p: *mut Node, count: u32) -> i32 {
    unsafe {
        let Payload::Formats(cursor) = &mut (*p).payload else {
            return NOT_IMPL;
        };
        let available = 1 - *cursor;
        *cursor = (*cursor + count.min(1)).min(1);
        i32::from(count > available)
    }
}
unsafe extern "system" fn reset(p: *mut Node) -> i32 {
    unsafe {
        (*p).payload = Payload::Formats(0);
    }
    0
}
unsafe extern "system" fn clone_enum(p: *mut Node, out: *mut *mut c_void) -> i32 {
    if out.is_null() {
        return POINTER;
    }
    unsafe {
        let Payload::Formats(cursor) = (*p).payload else {
            return NOT_IMPL;
        };
        *out = node(
            (&ENUM as *const EnumTable).cast(),
            iid(0x103),
            Payload::Formats(cursor),
        )
        .cast();
    }
    0
}
unsafe extern "system" fn continue_drag(p: *mut Node, escape: i32, keys: u32) -> i32 {
    unsafe {
        let Payload::Source { cancel, hwnd } = &(*p).payload else {
            return 0x40101;
        };
        if escape != 0 || cancel.load(Ordering::Acquire) || IsWindow(*hwnd) == 0 || keys & 2 != 0 {
            return 0x40101; // DRAGDROP_S_CANCEL
        }
        if keys & 1 == 0 { 0x40100 } else { 0 } // DROP only on left-button release
    }
}
unsafe extern "system" fn feedback(_: *mut Node, _: u32) -> i32 {
    0x40102
}

fn drop_bytes(path: &Path) -> Vec<u8> {
    // DROPFILES is 20 bytes on both Win32 and Win64, followed by double-NUL UTF-16.
    let mut bytes = vec![0u8; 20];
    bytes[..4].copy_from_slice(&20u32.to_le_bytes());
    bytes[16..20].copy_from_slice(&1u32.to_le_bytes());
    for unit in path.as_os_str().encode_wide().chain([0, 0]) {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    bytes
}
pub fn drag(path: &Path, hwnd: isize, cancel: Arc<AtomicBool>) -> Result<bool, String> {
    if !path.is_absolute() || !path.is_file() {
        return Err("MIDI file is unavailable".into());
    }
    let lease = crate::midi_files::lease(path).map_err(|e| e.to_string())?;
    unsafe {
        let hr = OleInitialize(null_mut());
        if hr < 0 {
            return Err(format!("UI thread cannot initialize OLE: {hr:#x}"));
        }
        let data = node(
            (&DATA as *const DataTable).cast(),
            iid(0x10e),
            Payload::Data(drop_bytes(path), Some(lease)),
        );
        let source = node(
            (&SOURCE as *const SourceTable).cast(),
            iid(0x121),
            Payload::Source { cancel, hwnd },
        );
        let mut effect = 0;
        let hr = DoDragDrop(data.cast(), source.cast(), 1, &mut effect);
        release(source);
        release(data);
        OleUninitialize();
        if hr < 0 {
            Err(format!("MIDI transfer failed: {hr:#x}"))
        } else {
            Ok(hr == 0x40100 && effect & 1 != 0)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ole_drag_enters_and_cancels_repeatedly() {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetCurrentThreadId() -> u32;
        }
        #[link(name = "user32")]
        unsafe extern "system" {
            fn PostThreadMessageW(id: u32, msg: u32, wp: usize, lp: isize) -> i32;
        }
        let path = std::env::temp_dir().join(format!("acid-drag-test-{}.mid", std::process::id()));
        std::fs::write(&path, crate::midi_generator::midi(&[], 16)).unwrap();
        let id = unsafe { GetCurrentThreadId() };
        let done = Arc::new(AtomicBool::new(false));
        let stopped = done.clone();
        // A headless runner has no physical mouse events. Wake OLE's modal message loop
        // so QueryContinueDrag can observe the cancellation, as a real mouse move would.
        let wake = std::thread::spawn(move || {
            for _ in 0..500 {
                if stopped.load(Ordering::Acquire) {
                    break;
                }
                unsafe {
                    PostThreadMessageW(id, 0x200, 0, 0);
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        });
        for _ in 0..32 {
            assert!(!drag(&path, 0, Arc::new(AtomicBool::new(true))).unwrap());
        }
        done.store(true, Ordering::Release);
        wake.join().unwrap();
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn unicode_hdrop_is_owned_independently_and_enumerable() {
        unsafe {
            let bytes = drop_bytes(Path::new("C:\\Music\\\u{e9}tude.mid"));
            let data = node(
                (&DATA as *const DataTable).cast(),
                iid(0x10e),
                Payload::Data(bytes.clone(), None),
            );
            let mut enumeration = null_mut();
            assert_eq!(formats(data, 1, &mut enumeration), 0);
            let mut f = format();
            assert_eq!(next(enumeration.cast(), 1, &mut f, null_mut()), 0);
            assert_eq!(next(enumeration.cast(), 1, &mut f, null_mut()), 1);
            let mut medium = Medium {
                medium: 0,
                handle: null_mut(),
                owner: null_mut(),
            };
            assert_eq!(get(data, &f, &mut medium), 0);
            release(enumeration.cast());
            release(data);
            let ptr = GlobalLock(medium.handle);
            assert_eq!(
                std::slice::from_raw_parts(ptr.cast::<u8>(), bytes.len()),
                bytes
            );
            assert_eq!(&bytes[bytes.len() - 4..], &[0, 0, 0, 0]);
            GlobalUnlock(medium.handle);
            GlobalFree(medium.handle);
        }
    }
}
