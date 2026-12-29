fn main() {
    let sources = [
        "vendor/hyrec2/hyrectools.c",
        "vendor/hyrec2/helium.c",
        "vendor/hyrec2/hydrogen.c",
        "vendor/hyrec2/history.c",
        "vendor/hyrec2/energy_injection.c",
        "src/simulation/cosmology/hyrec_bridge.c",
    ];

    let mut build = cc::Build::new();
    build
        .include("vendor/hyrec2")
        .files(sources)
        .define("_DEFAULT_SOURCE", None)
        .define("_USE_MATH_DEFINES", None)
        .define("_CRT_SECURE_NO_WARNINGS", None)
        .flag_if_supported("-std=c99")
        .warnings(false)
        .compile("hyrec2");

    for source in sources {
        println!("cargo:rerun-if-changed={source}");
    }
    println!("cargo:rerun-if-changed=assets/cosmology/hyrec2");

    if cfg!(target_family = "unix") {
        println!("cargo:rustc-link-lib=m");
    }
}
