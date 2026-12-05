// Windows only: Spout output. Loads SpoutDX.dll (Spout SDK, BSD licence; TileSmith's built-in copy in resources/spout)
// and calls the same SpoutDX methods the Electron build calls through koffi. SpoutDX is a C++ class: its methods are
// exported under their decorated names and take the object as their first argument (one calling convention on x64).
// Frames come from the page through the same WebView2 shared memory as NDI® (shm.rs), keyed by the sender's id.
use libloading::Library;
use serde::Serialize;
use std::collections::HashMap;
use std::ffi::{c_char, c_void, CStr, CString};
use std::path::PathBuf;
use std::sync::Mutex;

type Obj = *mut c_void;
struct Lib {
    _lib: Library,
    ctor: unsafe extern "C" fn(Obj) -> Obj,
    set_name: unsafe extern "C" fn(Obj, *const c_char) -> bool,
    set_format: unsafe extern "C" fn(Obj, i32),
    send: unsafe extern "C" fn(Obj, *const u8, u32, u32, u32) -> bool,
    release: unsafe extern "C" fn(Obj),
    get_name: unsafe extern "C" fn(Obj) -> *const c_char,
    open: unsafe extern "C" fn(Obj, *mut c_void) -> bool,
    close: unsafe extern "C" fn(Obj),
    device: unsafe extern "C" fn(Obj) -> *mut c_void,
    num_adapters: unsafe extern "C" fn(Obj) -> i32,
    adapter_name: unsafe extern "C" fn(Obj, i32, *mut c_char, i32) -> bool,
    get_adapter: unsafe extern "C" fn(Obj) -> i32,
    set_adapter: unsafe extern "C" fn(Obj, i32) -> bool,
    set_preferred: unsafe extern "C" fn(Obj, i32) -> bool,
    log_file: unsafe extern "C" fn(Obj, *const c_char, bool),
}

// a SpoutDX object: zeroed memory far larger than the class needs, kept for the whole session (as in Electron)
fn new_obj(l: &Lib) -> Result<Obj, String> {
    let lay = std::alloc::Layout::from_size_align(1 << 20, 16).unwrap();
    let p = unsafe { std::alloc::alloc_zeroed(lay) } as Obj;
    if p.is_null() {
        return Err("Not enough memory for the Spout sender".into());
    }
    unsafe { (l.ctor)(p) };
    Ok(p)
}

#[derive(Default)]
pub struct Spout {
    lib: Mutex<Option<&'static Lib>>,
    // sender id (made by the page) -> SpoutDX object
    senders: Mutex<HashMap<u32, usize>>,
    // spare objects from stopped senders, reused instead of allocating new ones
    spare: Mutex<Vec<usize>>,
}

#[derive(Serialize)]
pub struct Info {
    kind: &'static str,
    gpus: Vec<String>,
    log: String,
}
#[derive(Serialize)]
pub struct Started {
    name: String,
    gpu: String,
}

fn cstr(buf: &[u8]) -> String {
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    String::from_utf8_lossy(&buf[..end]).trim().to_string()
}

impl Spout {
    fn load(&self, res: Option<PathBuf>) -> Result<&'static Lib, String> {
        let mut g = self.lib.lock().unwrap();
        if let Some(l) = *g {
            return Ok(l);
        }
        let f = res.map(|r| r.join("spout").join("SpoutDX.dll")).filter(|f| f.exists()).ok_or("Spout is not built into this copy of TileSmith.")?;
        let l = unsafe {
            let lib = Library::new(&f).map_err(|e| format!("SpoutDX.dll failed to load ({}). {e}", f.display()))?;
            macro_rules! f {
                ($n:literal) => {
                    *lib.get(concat!($n, "\0").as_bytes()).map_err(|e| format!("SpoutDX.dll: {} {e}", $n))?
                };
            }
            Lib {
                ctor: f!("??0spoutDX@@QEAA@XZ"),
                set_name: f!("?SetSenderName@spoutDX@@QEAA_NPEBD@Z"),
                set_format: f!("?SetSenderFormat@spoutDX@@QEAAXW4DXGI_FORMAT@@@Z"),
                send: f!("?SendImage@spoutDX@@QEAA_NPEBEIII@Z"),
                release: f!("?ReleaseSender@spoutDX@@QEAAXXZ"),
                get_name: f!("?GetName@spoutDX@@QEAAPEBDXZ"),
                open: f!("?OpenDirectX11@spoutDX@@QEAA_NPEAUID3D11Device@@@Z"),
                close: f!("?CloseDirectX11@spoutDX@@QEAAXXZ"),
                device: f!("?GetDX11Device@spoutDX@@QEAAPEAUID3D11Device@@XZ"),
                num_adapters: f!("?GetNumAdapters@spoutDX@@QEAAHXZ"),
                adapter_name: f!("?GetAdapterName@spoutDX@@QEAA_NHPEADH@Z"),
                get_adapter: f!("?GetAdapter@spoutDX@@QEAAHXZ"),
                set_adapter: f!("?SetAdapter@spoutDX@@QEAA_NH@Z"),
                set_preferred: f!("?SetPreferredAdapter@spoutDX@@QEAA_NH@Z"),
                log_file: f!("?EnableSpoutLogFile@spoutDX@@QEAAXPEBD_N@Z"),
                _lib: lib,
            }
        };
        let l: &'static Lib = Box::leak(Box::new(l));
        *g = Some(l);
        Ok(l)
    }

    fn gpu_names(l: &Lib, o: Obj) -> Vec<String> {
        let mut r: Vec<String> = vec![];
        let n = unsafe { (l.num_adapters)(o) };
        for i in 0..n.max(0) {
            let mut b = [0u8; 256];
            if !unsafe { (l.adapter_name)(o, i, b.as_mut_ptr() as *mut c_char, 256) } {
                continue;
            }
            let mut t = cstr(&b);
            if t.is_empty() {
                t = format!("Graphics card {}", i + 1);
            }
            if r.contains(&t) {
                t = format!("{t} ({})", i + 1);
            }
            r.push(t);
        }
        r
    }

    // At start: whether Spout is built in, and the graphics cards it can share on (for Spout options › Graphics card).
    pub fn info(&self, res: Option<PathBuf>, log_dir: Option<PathBuf>) -> Option<Info> {
        let l = self.load(res).ok()?;
        let o = new_obj(l).ok()?;
        let mut log = String::new();
        if let Some(d) = log_dir {
            let _ = std::fs::create_dir_all(&d);
            let p = d.join("spout-log.txt");
            if let Ok(c) = CString::new(p.to_string_lossy().as_bytes()) {
                unsafe { (l.log_file)(o, c.as_ptr(), false) };
                log = p.to_string_lossy().into();
            }
        }
        let gpus = Self::gpu_names(l, o);
        self.spare.lock().unwrap().push(o as usize);
        Some(Info { kind: "Spout", gpus, log })
    }

    // A sender on graphics card `gpu` (index into the info() list, -1 = Automatic: Windows' high-performance card, else
    // the first card that is not Intel or Microsoft), sharing RGBA frames under `name`.
    pub fn create(&self, res: Option<PathBuf>, id: u32, name: &str, gpu: i32) -> Result<Started, String> {
        let l = self.load(res)?;
        let o = match self.spare.lock().unwrap().pop() {
            Some(o) => o as Obj,
            None => new_obj(l)?,
        };
        unsafe {
            let mut ok = false;
            if gpu >= 0 {
                // the list skips cards without a name, so find the card by its place in the list
                let names = Self::gpu_names(l, o);
                let mut seen = 0;
                for i in 0..(l.num_adapters)(o) {
                    let mut b = [0u8; 256];
                    if !(l.adapter_name)(o, i, b.as_mut_ptr() as *mut c_char, 256) {
                        continue;
                    }
                    if seen == gpu && (seen as usize) < names.len() {
                        ok = (l.set_adapter)(o, i);
                        break;
                    }
                    seen += 1;
                }
            }
            if !ok && !(l.set_preferred)(o, 2) {
                let names = Self::gpu_names(l, o);
                if let Some(j) = names.iter().position(|n| !n.to_lowercase().contains("intel") && !n.to_lowercase().contains("microsoft")) {
                    (l.set_adapter)(o, j as i32);
                }
            }
            (l.open)(o, std::ptr::null_mut());
            if (l.device)(o).is_null() {
                self.spare.lock().unwrap().push(o as usize);
                return Err("Spout could not start DirectX 11 on the graphics card. Update the graphics driver, or pick another card under Spout options › Graphics card.".into());
            }
            (l.set_format)(o, 28); // DXGI_FORMAT_R8G8B8A8_UNORM, the canvas byte order
            let n = CString::new(name.replace('\0', "")).map_err(|e| e.to_string())?;
            (l.set_name)(o, n.as_ptr());
            let mut b = [0u8; 256];
            let gpu = if (l.adapter_name)(o, (l.get_adapter)(o), b.as_mut_ptr() as *mut c_char, 256) { cstr(&b) } else { String::new() };
            self.senders.lock().unwrap().insert(id, o as usize);
            Ok(Started { name: self.name_of(l, o).unwrap_or_else(|| name.into()), gpu })
        }
    }

    fn name_of(&self, l: &Lib, o: Obj) -> Option<String> {
        let p = unsafe { (l.get_name)(o) };
        (!p.is_null()).then(|| unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()).filter(|s| !s.is_empty())
    }

    // The page sends at most one frame per sender at a time. Returns false when Spout could not send it.
    pub fn send(&self, id: u32, w: u32, h: u32, px: &[u8]) -> Result<bool, String> {
        let l = (*self.lib.lock().unwrap()).ok_or("Spout is not loaded")?;
        let o = *self.senders.lock().unwrap().get(&id).ok_or("Spout sender was stopped")?;
        if px.len() < (w as usize) * (h as usize) * 4 {
            return Err("bad Spout frame".into());
        }
        Ok(unsafe { (l.send)(o as Obj, px.as_ptr(), w, h, 0) })
    }

    pub fn destroy(&self, id: u32) {
        let o = self.senders.lock().unwrap().remove(&id);
        if let (Some(o), Some(l)) = (o, *self.lib.lock().unwrap()) {
            unsafe {
                (l.release)(o as Obj);
                (l.close)(o as Obj);
            }
            self.spare.lock().unwrap().push(o);
        }
    }

    pub fn destroy_all(&self) {
        let ids: Vec<u32> = self.senders.lock().unwrap().keys().copied().collect();
        for id in ids {
            self.destroy(id);
        }
    }
}
