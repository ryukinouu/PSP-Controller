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
    tauri_build::build()
}
