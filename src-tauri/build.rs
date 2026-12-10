fn main() {
    // The PSP app's own C, built for this computer (see src/psp.rs).
    let psp = std::path::Path::new("../psp");
    let files = ["common/pctl_frame.c", "app/filter.c", "app/ring.c", "common/pctl_sizes.c"];
    let mut build = cc::Build::new();
    build.std("c11").warnings(true).include(psp.join("common"));
    for file in files {
        build.file(psp.join(file));
        println!("cargo:rerun-if-changed=../psp/{file}");
    }
    for header in ["common/pctl_proto.h", "common/pctl_frame.h", "app/filter.h", "app/ring.h"] {
        println!("cargo:rerun-if-changed=../psp/{header}");
    }
    build.compile("pspcode");
    psp_app();
    tauri_build::build()
}

/// Puts the PSP app (out/psp/PSPController, from tools/build-psp.sh) where psp_app.rs takes it
/// into the program, which keeps the copy on the memory stick up to date. Without it the
/// program is still built, for the tests and for working on the window, and copies nothing; a
/// build on GitHub (CI is set) must have it.
fn psp_app() {
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("cargo sets OUT_DIR"));
    let from = std::path::Path::new("..").join("out").join("psp").join("PSPController");
    println!("cargo:rerun-if-env-changed=CI");
    for name in ["EBOOT.PBP", "pctlusb.prx"] {
        let path = from.join(name);
        println!("cargo:rerun-if-changed={}", path.display());
        let bytes = std::fs::read(&path).unwrap_or_default();
        if bytes.is_empty() {
            if std::env::var_os("CI").is_some() {
                panic!("out/psp/PSPController/{name} is not there: build the PSP parts first (tools/build-psp.sh)");
            }
            println!("cargo:warning=out/psp/PSPController/{name} is not there, so this build cannot copy the PSP app to the memory stick (build the PSP parts first: see README)");
        }
        std::fs::write(out.join(name), bytes).expect("OUT_DIR can be written");
    }
}
