// Windows only: NDI® frames through WebView2 shared memory. Sending a 33 MB 4K frame to Rust as an IPC message took
// 400 to 600 ms on Windows (2 frames a second). Instead each NDI® source gets one block of memory that both the page
// and Rust can see: Rust makes it with WebView2 (CreateSharedBuffer) and hands it to the page (PostSharedBufferToScript,
// it arrives as a 'sharedbufferreceived' event), the page writes each frame into it, and a small message tells Rust
// to send it. Only one frame per source is in flight (the page waits for the answer), so the memory is never written
// while NDI® reads it.
use std::collections::HashMap;
use std::sync::{mpsc, Mutex};
use tauri::WebviewWindow;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2Environment12, ICoreWebView2SharedBuffer, ICoreWebView2_17, COREWEBVIEW2_SHARED_BUFFER_ACCESS_READ_WRITE,
};
use windows_core::{Interface, HSTRING, PCWSTR};

struct Buf {
    com: ICoreWebView2SharedBuffer,
    ptr: usize,
    size: usize,
}
// The COM object is only created and closed on the window's thread; other threads only read the memory it points at.
unsafe impl Send for Buf {}

#[derive(Default)]
pub struct Shm(Mutex<HashMap<u32, Buf>>);

impl Shm {
    // Makes (or remakes, bigger) the shared memory for NDI® source `id` and posts it to the page.
    pub fn create(&self, win: &WebviewWindow, id: u32, size: usize) -> Result<(), String> {
        self.close(win, id);
        let (tx, rx) = mpsc::channel::<Result<Buf, String>>();
        win.with_webview(move |pw| {
            let r = (|| -> Result<Buf, String> {
                unsafe {
                    let env: ICoreWebView2Environment12 = pw.environment().cast().map_err(|e| format!("WebView2 is too old for shared memory: {e}"))?;
                    let com = env.CreateSharedBuffer(size as u64).map_err(|e| e.to_string())?;
                    let mut p: *mut u8 = std::ptr::null_mut();
                    com.Buffer(&mut p).map_err(|e| e.to_string())?;
                    let wv: ICoreWebView2_17 = pw.controller().CoreWebView2().and_then(|w| w.cast()).map_err(|e| e.to_string())?;
                    let json = HSTRING::from(format!("{{\"ndi\":{id}}}"));
                    wv.PostSharedBufferToScript(&com, COREWEBVIEW2_SHARED_BUFFER_ACCESS_READ_WRITE, PCWSTR(json.as_ptr()))
                        .map_err(|e| e.to_string())?;
                    Ok(Buf { com, ptr: p as usize, size })
                }
            })();
            let _ = tx.send(r);
        })
        .map_err(|e| e.to_string())?;
        let b = rx.recv_timeout(std::time::Duration::from_secs(5)).map_err(|_| "WebView2 did not answer".to_string())??;
        self.0.lock().unwrap().insert(id, b);
        Ok(())
    }

    // Runs f on the first `len` bytes of source `id`'s shared memory. The lock is held while f runs, so the memory
    // cannot be closed under it.
    pub fn with<R>(&self, id: u32, len: usize, f: impl FnOnce(&[u8]) -> R) -> Result<R, String> {
        let g = self.0.lock().unwrap();
        let b = g.get(&id).ok_or("no shared memory for this NDI® source")?;
        if len > b.size {
            return Err(format!("frame is {len} bytes, shared memory only {}", b.size));
        }
        Ok(f(unsafe { std::slice::from_raw_parts(b.ptr as *const u8, len) }))
    }

    pub fn close(&self, win: &WebviewWindow, id: u32) {
        if let Some(b) = self.0.lock().unwrap().remove(&id) {
            let _ = win.with_webview(move |_| {
                let b = b;
                unsafe {
                    let _ = b.com.Close();
                }
            });
        }
    }
}
