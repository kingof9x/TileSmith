fn main() {
    slint_build::compile_with_config(
        "ui/app.slint",
        slint_build::CompilerConfiguration::new().with_style("fluent".into()),
    )
    .unwrap();
    // the build date shown in the Info window (UTC, from the clock when this was built)
    let days = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() / 86400)
        .unwrap_or(0) as i64;
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    println!("cargo:rustc-env=TS_BUILD_DATE={y:04}-{m:02}-{d:02}");
    if std::env::var("TARGET").unwrap_or_default().contains("android") {
        android_java();
    }
}

/// Android: the file picker helper (java/com/tilesmith/TsPick.java) compiled to Android's format (classes.dex), which
/// android.rs loads from memory. The same steps and tools as Slint's own Java helper.
fn android_java() {
    use android_build::{Dexer, JavaBuild};
    let out: std::path::PathBuf = std::env::var_os("OUT_DIR").unwrap().into();
    let cls = out.join("java");
    let _ = std::fs::remove_dir_all(&cls);
    std::fs::create_dir_all(&cls).unwrap();
    let jar = android_build::android_jar(None).expect("No Android platforms found");
    let src = "java/com/tilesmith/TsPick.java";
    let o = JavaBuild::new()
        .file(src)
        .class_path(&jar)
        .classes_out_dir(&cls)
        .java_source_version(8)
        .java_target_version(8)
        .command()
        .expect("javac")
        .args(["-encoding", "UTF-8"])
        .output()
        .expect("javac");
    assert!(o.status.success(), "Java compilation failed: {}", String::from_utf8_lossy(&o.stderr));
    let o = Dexer::new()
        .android_jar(&jar)
        .class_path(&cls)
        .collect_classes(&cls)
        .unwrap()
        .release(true)
        .android_min_api(20)
        .out_dir(out)
        .command()
        .expect("d8")
        .output()
        .expect("d8");
    assert!(o.status.success(), "Dex conversion failed: {}", String::from_utf8_lossy(&o.stderr));
    println!("cargo:rerun-if-changed={src}");
}
