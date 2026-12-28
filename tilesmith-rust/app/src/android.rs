//! Android: the app's own folder (settings, the autosaved session, your tile library), saving files to
//! Downloads/TileSmith and offering them in the share sheet, and opening links in the browser, all through Android's
//! Java API (JNI), with no Java code of our own. Like today's phone app, every file you save goes through the share
//! sheet, so you can send it by email, to a chat or to your cloud storage straight away.
use jni::objects::{JObject, JValue};
use jni::{JNIEnv, JavaVM};
use std::path::PathBuf;
use std::sync::OnceLock;

static APP: OnceLock<slint::android::AndroidApp> = OnceLock::new();

pub fn init(app: &slint::android::AndroidApp) {
    let _ = APP.set(app.clone());
}

/// the app's private folder (kept until the app is removed)
pub fn data_dir() -> Option<PathBuf> {
    APP.get()?.internal_data_path()
}

/// runs f with the Java environment and the activity; a Java exception becomes an error
fn with_env<R>(f: impl FnOnce(&mut JNIEnv, &JObject) -> jni::errors::Result<R>) -> Result<R, String> {
    let app = APP.get().ok_or("the app is not ready")?;
    let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr() as *mut jni::sys::JavaVM) }.map_err(|e| e.to_string())?;
    let mut env = vm.attach_current_thread().map_err(|e| e.to_string())?;
    // the activity is a global reference android-activity keeps; JObject does not free it
    let act = unsafe { JObject::from_raw(app.activity_as_ptr() as jni::sys::jobject) };
    let r = env.with_local_frame(32, |env| f(env, &act));
    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_describe();
        let _ = env.exception_clear();
        return Err("Android refused".into());
    }
    r.map_err(|e| e.to_string())
}

fn sdk(env: &mut JNIEnv) -> jni::errors::Result<i32> {
    env.get_static_field("android/os/Build$VERSION", "SDK_INT", "I")?.i()
}

fn uri_parse<'a>(env: &mut JNIEnv<'a>, s: &str) -> jni::errors::Result<JObject<'a>> {
    let js = env.new_string(s)?;
    env.call_static_method("android/net/Uri", "parse", "(Ljava/lang/String;)Landroid/net/Uri;", &[JValue::Object(&js)])?.l()
}

/// opens a web page or an email (mailto:) in the app the phone uses for it
pub fn open_url(url: &str) -> Result<(), String> {
    with_env(|env, act| {
        let u = uri_parse(env, url)?;
        let action = env.new_string("android.intent.action.VIEW")?;
        let i = env.new_object("android/content/Intent", "(Ljava/lang/String;Landroid/net/Uri;)V", &[JValue::Object(&action), JValue::Object(&u)])?;
        env.call_method(act, "startActivity", "(Landroid/content/Intent;)V", &[JValue::Object(&i)])?;
        Ok(())
    })
}

/// saves a file to Downloads/TileSmith and offers it in the share sheet. Returns where it went, as the user sees it.
/// Android 9 and older keep it in the app's own folder on the phone's storage instead (no share sheet there).
pub fn publish(name: &str, mime: &str, bytes: &[u8], share: bool) -> Result<String, String> {
    publish_mail(name, mime, bytes, share, None)
}

/// publish(), and when shared, a ready email: to, subject and text (the bug report)
pub fn publish_mail(name: &str, mime: &str, bytes: &[u8], share: bool, mail: Option<(&str, &str, &str)>) -> Result<String, String> {
    with_env(|env, act| {
        if sdk(env)? < 29 {
            let dir = env.call_method(act, "getExternalFilesDir", "(Ljava/lang/String;)Ljava/io/File;", &[JValue::Object(&JObject::null())])?.l()?;
            let p = env.call_method(&dir, "getAbsolutePath", "()Ljava/lang/String;", &[])?.l()?;
            let p: String = env.get_string(&p.into())?.into();
            let f = PathBuf::from(p).join(name);
            return Ok(match std::fs::write(&f, bytes) {
                Ok(()) => format!("Saved {}", f.display()),
                Err(e) => format!("Could not save {name}: {e}"),
            });
        }
        // MediaStore: a new entry in Downloads/TileSmith, then the bytes into it
        let cv = env.new_object("android/content/ContentValues", "()V", &[])?;
        for (k, v) in [("_display_name", name), ("mime_type", mime), ("relative_path", "Download/TileSmith")] {
            let (k, v) = (env.new_string(k)?, env.new_string(v)?);
            env.call_method(&cv, "put", "(Ljava/lang/String;Ljava/lang/String;)V", &[JValue::Object(&k), JValue::Object(&v)])?;
        }
        let cr = env.call_method(act, "getContentResolver", "()Landroid/content/ContentResolver;", &[])?.l()?;
        let coll = env.get_static_field("android/provider/MediaStore$Downloads", "EXTERNAL_CONTENT_URI", "Landroid/net/Uri;")?.l()?;
        let u = env
            .call_method(&cr, "insert", "(Landroid/net/Uri;Landroid/content/ContentValues;)Landroid/net/Uri;", &[JValue::Object(&coll), JValue::Object(&cv)])?
            .l()?;
        if u.is_null() {
            return Ok(format!("Could not save {name} to Downloads."));
        }
        let os = env.call_method(&cr, "openOutputStream", "(Landroid/net/Uri;)Ljava/io/OutputStream;", &[JValue::Object(&u)])?.l()?;
        let arr = env.byte_array_from_slice(bytes)?;
        env.call_method(&os, "write", "([B)V", &[JValue::Object(&arr)])?;
        env.call_method(&os, "close", "()V", &[])?;
        if !share {
            return Ok(format!("Saved {name} to Downloads/TileSmith"));
        }
        // the share sheet, with permission for the chosen app to read the file
        let action = env.new_string("android.intent.action.SEND")?;
        let i = env.new_object("android/content/Intent", "(Ljava/lang/String;)V", &[JValue::Object(&action)])?;
        let ty = env.new_string(mime)?;
        env.call_method(&i, "setType", "(Ljava/lang/String;)Landroid/content/Intent;", &[JValue::Object(&ty)])?;
        let key = env.new_string("android.intent.extra.STREAM")?;
        env.call_method(&i, "putExtra", "(Ljava/lang/String;Landroid/os/Parcelable;)Landroid/content/Intent;", &[JValue::Object(&key), JValue::Object(&u)])?;
        env.call_method(&i, "addFlags", "(I)Landroid/content/Intent;", &[JValue::Int(1)])?;
        if let Some((to, subject, text)) = mail {
            for (k, v) in [("android.intent.extra.SUBJECT", subject), ("android.intent.extra.TEXT", text)] {
                let (k, v) = (env.new_string(k)?, env.new_string(v)?);
                env.call_method(&i, "putExtra", "(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;", &[JValue::Object(&k), JValue::Object(&v)])?;
            }
            let k = env.new_string("android.intent.extra.EMAIL")?;
            let to = env.new_string(to)?;
            let arr = env.new_object_array(1, "java/lang/String", &to)?;
            env.call_method(&i, "putExtra", "(Ljava/lang/String;[Ljava/lang/String;)Landroid/content/Intent;", &[JValue::Object(&k), JValue::Object(&arr)])?;
        }
        let ch = env
            .call_static_method("android/content/Intent", "createChooser", "(Landroid/content/Intent;Ljava/lang/CharSequence;)Landroid/content/Intent;", &[JValue::Object(&i), JValue::Object(&JObject::null())])?
            .l()?;
        env.call_method(act, "startActivity", "(Landroid/content/Intent;)V", &[JValue::Object(&ch)])?;
        Ok(format!("Saved {name} to Downloads/TileSmith"))
    })
}

/// the MIME type Android files a saved file under
pub fn mime_of(name: &str) -> &'static str {
    match name.rsplit('.').next().unwrap_or("").to_ascii_lowercase().as_str() {
        "png" => "image/png",
        "pdf" => "application/pdf",
        "svg" => "image/svg+xml",
        "psd" => "image/vnd.adobe.photoshop",
        "zip" => "application/zip",
        "xml" => "text/xml",
        "json" | "tilesmith" => "application/json",
        _ => "application/octet-stream",
    }
}

// ---------- the file picker (java/com/tilesmith/TsPick.java)

static DEX: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/classes.dex"));
static PICK_CLASS: OnceLock<jni::objects::GlobalRef> = OnceLock::new();

type PickCb = Box<dyn FnOnce(Option<(String, Vec<u8>)>)>;
thread_local! {
    static CBS: std::cell::RefCell<std::collections::HashMap<i32, PickCb>> = std::cell::RefCell::new(Default::default());
}
static NEXT: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(1);

/// the helper class, loaded from memory the first time, with its call back into Rust
fn pick_class<'a>(env: &mut JNIEnv<'a>, act: &JObject) -> jni::errors::Result<jni::objects::JClass<'a>> {
    if PICK_CLASS.get().is_none() {
        let cl = env.call_method(act, "getClassLoader", "()Ljava/lang/ClassLoader;", &[])?.l()?;
        // Safety: DEX is 'static and the class loader only reads it
        let buf = unsafe { env.new_direct_byte_buffer(DEX.as_ptr() as *mut u8, DEX.len()) }?;
        let ld = env.new_object("dalvik/system/InMemoryDexClassLoader", "(Ljava/nio/ByteBuffer;Ljava/lang/ClassLoader;)V", &[JValue::Object(&buf), JValue::Object(&cl)])?;
        let name = env.new_string("com.tilesmith.TsPick")?;
        let c = env.call_method(&ld, "loadClass", "(Ljava/lang/String;)Ljava/lang/Class;", &[JValue::Object(&name)])?.l()?;
        let c = jni::objects::JClass::from(c);
        env.register_native_methods(
            &c,
            &[jni::NativeMethod { name: "picked".into(), sig: "(I[BLjava/lang/String;)V".into(), fn_ptr: picked as *mut std::ffi::c_void }],
        )?;
        let _ = PICK_CLASS.set(env.new_global_ref(&c)?);
    }
    let g = PICK_CLASS.get().unwrap();
    Ok(jni::objects::JClass::from(env.new_local_ref(g.as_obj())?))
}

/// shows Android's file picker for files of this type ("*/*", "image/*", "application/json"); cb gets the file's
/// name and bytes, or None when nothing was picked
pub fn pick(mime: &str, cb: impl FnOnce(Option<(String, Vec<u8>)>) + 'static) -> Result<(), String> {
    let req = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    CBS.with(|c| c.borrow_mut().insert(req, Box::new(cb)));
    let r = with_env(|env, act| {
        let c = pick_class(env, act)?;
        let m = env.new_string(mime)?;
        env.call_static_method(&c, "pick", "(Landroid/app/Activity;ILjava/lang/String;)V", &[JValue::Object(act), JValue::Int(req), JValue::Object(&m)])?;
        Ok(())
    });
    if r.is_err() {
        CBS.with(|c| c.borrow_mut().remove(&req));
    }
    r
}

/// TsPick.picked(): runs on Android's own thread; the result goes to the app's thread
extern "system" fn picked(mut env: JNIEnv, _c: jni::objects::JClass, req: jni::sys::jint, data: jni::objects::JByteArray, name: jni::objects::JString) {
    let bytes = if data.is_null() { None } else { env.convert_byte_array(&data).ok() };
    let name: Option<String> = if name.is_null() { None } else { env.get_string(&name).ok().map(|s| s.into()) };
    let r = bytes.map(|b| (name.unwrap_or_default(), b));
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(cb) = CBS.with(|c| c.borrow_mut().remove(&req)) {
            cb(r)
        }
    });
}
