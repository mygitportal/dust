// With the `bundled-engine` feature, copy the Dust engine into OUT_DIR so the app can embed it
// and ship as one file. Without the feature the app uses a `dust` executable next to it.
use std::{env, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-env-changed=DUST_ENGINE_BIN");
    if env::var_os("CARGO_FEATURE_BUNDLED_ENGINE").is_none() {
        return;
    }
    let manifest = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("set by cargo"));
    let name = if env::var_os("CARGO_CFG_WINDOWS").is_some() {
        "dust.exe"
    } else {
        "dust"
    };
    let source = env::var_os("DUST_ENGINE_BIN")
        .map(PathBuf::from)
        .unwrap_or_else(|| manifest.join("../target/release").join(name));
    println!("cargo:rerun-if-changed={}", source.display());
    let bytes = fs::read(&source).unwrap_or_else(|e| {
        panic!(
            "bundled-engine needs the Dust engine at {} ({e}). Build it first: cargo build --locked --release --bin dust",
            source.display()
        )
    });
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("set by cargo"));
    fs::write(out.join("dust-engine.bin"), &bytes).expect("write the embedded engine");
    // FNV-1a only names the extracted copy; the app checks every byte before each scan.
    let tag = bytes.iter().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3)
    });
    println!("cargo:rustc-env=DUST_ENGINE_TAG={tag:016x}");
}
