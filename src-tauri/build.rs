fn main() {
    edition();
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
    // PSP_CONTROLLER_CHECK_ONLY: for type-checking another system's code on this one
    // (cargo check --target aarch64-apple-darwin on a PC with no C compiler for a Mac). Nothing
    // is linked then, so the C is left out; never set for a build.
    println!("cargo:rerun-if-env-changed=PSP_CONTROLLER_CHECK_ONLY");
    if std::env::var_os("PSP_CONTROLLER_CHECK_ONLY").is_none() {
        build.compile("pspcode");
    }
    psp_app();
    tauri_build::build()
}

/// The base version or the Pro version (src/edition.rs): the Pro version is built from a tree
/// that has the folder pro/, with the feature `pro`. The two have to agree, so that neither is
/// ever built by mistake for the other. RAVEN_BASE=1 builds the base version from a tree that
/// has pro/, on purpose.
fn edition() {
    println!("cargo:rerun-if-env-changed=RAVEN_BASE");
    let folder = std::path::Path::new("../pro/src").is_dir();
    if folder {
        println!("cargo:rerun-if-changed=../pro/src");
    }
    let feature = std::env::var_os("CARGO_FEATURE_PRO").is_some();
    let base_asked = std::env::var_os("RAVEN_BASE").is_some_and(|v| v == "1");
    let wrong = match (folder, feature, base_asked) {
        (true, false, false) => Some("the folder pro/ is here, so this is the Pro version: build it with `--features pro` (npm run exe, npm run bundle, npm run tauri and npm run test:core do), or set RAVEN_BASE=1 for the base version"),
        (false, true, _) => Some("the feature `pro` is on, but the folder pro/ is not here: the Pro version's files are not part of this repository"),
        (true, true, true) => Some("RAVEN_BASE=1 asks for the base version, but the feature `pro` is on"),
        _ => None,
    };
    if let Some(wrong) = wrong {
        eprintln!("PSP-Controller: {wrong}.");
        std::process::exit(1);
    }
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
