fn main() {
    println!("cargo:rerun-if-changed=src/optix.cpp");
    #[cfg(feature = "optix")]
    if std::env::var("CARGO_CFG_TARGET_OS").unwrap() == "windows" {
        let mut build = cc::Build::new();
        #[cfg(feature = "optix-trace")]
        {
            println!("cargo:rerun-if-changed=src/trace.cu");
            build.define("LIGHT_TRACE", None);
            let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
            let mut nvcc = std::process::Command::new("nvcc");
            for var in ["CUDA_INCLUDE", "OPTIX_INCLUDE"] {
                nvcc.arg("-I")
                    .arg(std::env::var_os(var).expect("Missing SDK include path"));
            }
            assert!(
                nvcc.args(["--ptx", "-arch=compute_75", "src/trace.cu", "-o"])
                    .arg(out.join("trace.ptx"))
                    .status()
                    .expect("Install nvcc for optix-trace")
                    .success()
            );
        }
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
