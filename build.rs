fn main() {
    println!("cargo:rerun-if-changed=src/optix.cpp");
    #[cfg(feature = "optix")]
    if std::env::var("CARGO_CFG_TARGET_OS").unwrap() == "windows" {
        let mut build = cc::Build::new();
        for var in ["CUDA_INCLUDE", "OPTIX_INCLUDE"] {
            println!("cargo:rerun-if-env-changed={var}");
            build.include(
                std::env::var_os(var)
                    .unwrap_or_else(|| panic!("Set {var} to the SDK include directory")),
            );
        }
        build
            .cpp(true)
            .cpp_link_stdlib(None)
            .flag_if_supported("-fno-exceptions")
            .flag_if_supported("-fno-rtti")
            .file("src/optix.cpp")
            .compile("light_optix");
        println!("cargo:rustc-link-lib=cfgmgr32");
        println!("cargo:rustc-link-lib=advapi32");
    }
}
