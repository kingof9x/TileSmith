//! Windows: a crash outside Rust (a graphics driver, Direct3D) closes the app without a panic, so the exception code and
//! the program file it happened in are written to the log first.
use windows_sys::Win32::System::Diagnostics::Debug::{
    SetUnhandledExceptionFilter, EXCEPTION_POINTERS,
};
use windows_sys::Win32::System::LibraryLoader::{GetModuleFileNameW, GetModuleHandleExW};

unsafe extern "system" fn filter(info: *const EXCEPTION_POINTERS) -> i32 {
    let (mut code, mut addr) = (0u32, std::ptr::null_mut());
    if !info.is_null() && !(*info).ExceptionRecord.is_null() {
        let r = &*(*info).ExceptionRecord;
        code = r.ExceptionCode as u32;
        addr = r.ExceptionAddress;
    }
    // GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT
    let mut m = std::ptr::null_mut();
    let mut name = String::from("?");
    if GetModuleHandleExW(4 | 2, addr as *const u16, &mut m) != 0 {
        let mut buf = [0u16; 260];
        let n = GetModuleFileNameW(m, buf.as_mut_ptr(), 260) as usize;
        name = String::from_utf16_lossy(&buf[..n.min(260)]);
    }
    crate::files::log(&format!(
        "CRASH (Windows exception 0x{code:08X} at {addr:?} in {name})"
    ));
    0 // EXCEPTION_CONTINUE_SEARCH: Windows ends the app as before
}

pub fn catch() {
    unsafe {
        SetUnhandledExceptionFilter(Some(filter));
    }
}
