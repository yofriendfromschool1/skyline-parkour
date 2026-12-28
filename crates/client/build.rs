//! Turns DLSS on where NVIDIA's SDK is at hand: with the `dlss` feature, or with the
//! `dlss_sdk` flag that `scripts/get-dlss.ps1` sets for this computer. The two libraries
//! the game loads for it are put beside the program, as NVIDIA asks.

use std::path::{Path, PathBuf};
use std::{env, fs};

fn main() {
    println!("cargo:rustc-check-cfg=cfg(dlss)");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=DLSS_SDK");
    if env::var_os("CARGO_FEATURE_DLSS").is_none() && env::var_os("CARGO_CFG_DLSS_SDK").is_none() {
        return;
    }
    println!("cargo:rustc-cfg=dlss");
    let Some(sdk) = env::var_os("DLSS_SDK").map(PathBuf::from) else { return };
    // target/<profile>/build/.../out: the program ends up beside `build`.
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let Some(beside) = out.ancestors().find(|p| p.ends_with("build")).and_then(Path::parent) else { return };
    let from = if cfg!(windows) { sdk.join("lib/Windows_x86_64/rel") } else { sdk.join("lib/Linux_x86_64/rel") };
    for f in fs::read_dir(&from).into_iter().flatten().flatten().map(|f| f.path()) {
        let name = f.file_name().unwrap().to_string_lossy().into_owned();
        // Super resolution and ray reconstruction; frame generation is not used.
        let wanted = ["nvngx_dlss.dll", "nvngx_dlssd.dll"].contains(&name.as_str()) || name.starts_with("libnvidia-ngx-dlss.so") || name.starts_with("libnvidia-ngx-dlssd.so");
        if wanted {
            place(&f, &beside.join(&name));
        }
    }
    place(&sdk.join("LICENSE.txt"), &beside.join("NVIDIA-DLSS-LICENSE.txt"));
}

fn place(from: &Path, to: &Path) {
    println!("cargo:rerun-if-changed={}", from.display());
    let size = |p: &Path| fs::metadata(p).ok().map(|m| m.len());
    if size(from) != size(to)
        && let Err(e) = fs::copy(from, to)
    {
        println!("cargo:warning=could not put {} beside the game: {e}", from.display());
    }
}
