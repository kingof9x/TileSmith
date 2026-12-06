//! Writes the processor config zip for a project file: cargo run -p tilesmith-core --example cfgzip -- in.json out.zip
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let p = tilesmith_core::project::Project::from_json(&std::fs::read_to_string(&a[1]).unwrap())
        .unwrap();
    match tilesmith_core::proccfg::config_files(&p) {
        Ok(c) => {
            std::fs::write(
                &a[2],
                tilesmith_core::proccfg::zip_store(&c.files, (0x5b85, 0x6000)),
            )
            .unwrap();
            println!("{} {:?}", c.name, c.sum);
        }
        Err(e) => println!("{e}"),
    }
}
