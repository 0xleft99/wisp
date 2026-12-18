//! Build the shipped Rust sources in their own locked workspace. Library-level
//! Cargo patches are not inherited by applications. No registry edits, binary
//! downloads, source patching or changes to the application's manifest.
use std::{env, fs, io, path::Path, process::Command};
fn copy(src: &Path, dst: &Path) -> io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let e = entry?;
        let mut to = dst.join(e.file_name());
        if e.file_type()?.is_dir() {
            copy(&e.path(), &to)?;
        } else {
            if e.file_name() == "Cargo.toml.in" {
                to.set_file_name("Cargo.toml");
            }
            if e.file_name() == "Cargo.lock.in" {
                to.set_file_name("Cargo.lock");
            }
            if !to.exists() || fs::read(e.path())? != fs::read(&to)? {
                fs::copy(e.path(), to)?;
            }
        }
    }
    Ok(())
}
fn main() {
    println!("cargo:rerun-if-changed=engine");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=WISP_ENGINE_BUILD_DIR");
    let out = std::path::PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let src = out.join("source");
    copy(Path::new("engine"), &src).expect("unpack the Wisp engine sources");
    let target = out.join("native");
    let mut cargo = Command::new(env::var_os("CARGO").unwrap());
    cargo
        .current_dir(&src)
        .args([
            "rustc",
            "--locked",
            "--release",
            "--lib",
            "-p",
            "wisp-runtime",
            "--target-dir",
        ])
        .arg(&target)
        .env_remove("CARGO_BUILD_BUILD_DIR")
        .env_remove("CARGO_ENCODED_RUSTFLAGS")
        .env_remove("RUSTFLAGS")
        .env_remove("RUSTC_WORKSPACE_WRAPPER")
        .env_remove("CARGO_MAKEFLAGS")
        .env_remove("MAKEFLAGS")
        .env_remove("CARGO_REGISTRY_TOKEN")
        .env("CARGO_TERM_COLOR", "never");
    // Optional separate CI cache. Never reuse the parent Cargo build lock.
    if let Some(path) = env::var_os("WISP_ENGINE_BUILD_DIR") {
        cargo.env("CARGO_BUILD_BUILD_DIR", path);
    }
    let triple = env::var("TARGET").unwrap();
    let mut lib = target;
    if env::var("HOST").unwrap() != triple {
        cargo.args(["--target", &triple]);
        lib = lib.join(&triple);
    }
    let result = cargo
        .args(["--", "--print", "native-static-libs"])
        .output()
        .expect("run Cargo for the Wisp engine");
    let logs = String::from_utf8_lossy(&result.stderr);
    assert!(result.status.success(), "Wisp engine build failed:\n{logs}");
    let libs = logs
        .lines()
        .rev()
        .find_map(|line| line.split_once("native-static-libs: ").map(|(_, v)| v))
        .expect("rustc did not report native dependencies");
    println!(
        "cargo:rustc-link-search=native={}",
        lib.join("release").display()
    );
    println!("cargo:rustc-link-lib=static=wisp_runtime");
    let mut flags = libs.split_whitespace();
    while let Some(flag) = flags.next() {
        if flag == "-framework" {
            println!("cargo:rustc-link-lib=framework={}", flags.next().unwrap());
        } else if let Some(name) = flag.strip_prefix("-l") {
            println!("cargo:rustc-link-lib={name}");
        } else {
            panic!("unsupported platform link directive: {flag}")
        }
    }
}
