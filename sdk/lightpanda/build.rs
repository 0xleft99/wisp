use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-env-changed=LIGHTPANDA_LIB_DIR");
    println!("cargo:rerun-if-env-changed=LIGHTPANDA_SKIP_BUILD");
    println!("cargo:rerun-if-env-changed=LIGHTPANDA_FORCE_SOURCE");
    println!("cargo:rerun-if-env-changed=LIGHTPANDA_DOWNLOAD_BASE");
    println!("cargo:rerun-if-env-changed=LIGHTPANDA_SDK_TAG");
    println!("cargo:rerun-if-env-changed=LIGHTPANDA_ZIG_OPTIMIZE");
    println!("cargo:rerun-if-env-changed=LIGHTPANDA_ENGINE");
    println!("cargo:rerun-if-env-changed=LIGHTPANDA_PREFIX");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=include/lightpanda.h");
    println!("cargo:rerun-if-changed=../../src/embed.zig");
    println!("cargo:rerun-if-changed=../../build.zig");
    println!("cargo:rustc-check-cfg=cfg(lp_skip_native)");
    println!("cargo:rustc-check-cfg=cfg(lp_engine_system)");
    println!("cargo:rustc-check-cfg=cfg(lp_engine_bundled)");

    let mode = selected_mode();
    println!("cargo:warning=wisp engine={}", mode.as_str());
    println!("cargo:rustc-env=WISP_ENGINE_MODE={}", mode.as_str());
    match mode {
        EngineMode::System => println!("cargo:rustc-cfg=lp_engine_system"),
        EngineMode::Bundled => println!("cargo:rustc-cfg=lp_engine_bundled"),
    }

    if skip_native() {
        println!("cargo:rustc-cfg=lp_skip_native");
        return;
    }

    match mode {
        EngineMode::System => link_system(),
        EngineMode::Bundled => link_bundled(),
    }
}

#[derive(Clone, Copy)]
enum EngineMode {
    Bundled,
    System,
}

impl EngineMode {
    fn as_str(self) -> &'static str {
        match self {
            Self::Bundled => "bundled",
            Self::System => "system",
        }
    }
}

/// Compile-time choice. Several app crates should share one kernel:
/// `system` / auto-when-found never runs `zig build`.
fn selected_mode() -> EngineMode {
    match requested_mode() {
        Request::System => EngineMode::System,
        Request::Bundled => EngineMode::Bundled,
        Request::Auto => {
            if find_system_lib().is_ok() {
                EngineMode::System
            } else {
                EngineMode::Bundled
            }
        }
    }
}

enum Request {
    Auto,
    System,
    Bundled,
}

fn requested_mode() -> Request {
    if let Ok(v) = env::var("LIGHTPANDA_ENGINE") {
        let v = v.trim().to_ascii_lowercase();
        if !v.is_empty() {
            return match v.as_str() {
                "system" | "separate" | "shared" => Request::System,
                "bundled" | "integrated" | "together" => Request::Bundled,
                "auto" => Request::Auto,
                other => panic!("LIGHTPANDA_ENGINE={other} (use auto / system / bundled)"),
            };
        }
    }
    // Explicit features beat the default `auto`. `system` first so a
    // second app crate can force "do not compile the kernel".
    if env::var("CARGO_FEATURE_SYSTEM").is_ok() {
        return Request::System;
    }
    if env::var("CARGO_FEATURE_BUNDLED").is_ok() {
        return Request::Bundled;
    }
    Request::Auto
}

fn link_bundled() {
    let lib_dir = resolve_lib_dir();
    println!("cargo:rustc-link-search=native={}", lib_dir.display());
    println!("cargo:rustc-link-lib=dylib=lightpanda");
    // Prefer the just-built/cache library. `$ORIGIN` is a fallback so examples
    // still find a copied `.so` next to the binary.
    add_rpath(&lib_dir);
    add_origin_rpath();
    copy_runtime_lib(&lib_dir);
}

fn link_system() {
    let found = find_system_lib().unwrap_or_else(|err| {
        panic!(
            "system engine mode: {err}\n\
             \n\
             This crate was compiled without the kernel.\n\
             Install liblightpanda on this machine, or set LIGHTPANDA_LIB_DIR\n\
             to the directory that already has liblightpanda.so.\n\
             \n\
             To compile the kernel with this crate instead:\n\
               LIGHTPANDA_ENGINE=bundled cargo build --release"
        )
    });
    println!(
        "cargo:warning=wisp engine=system lib={}",
        found.dir.display()
    );
    println!("cargo:rustc-link-search=native={}", found.dir.display());
    println!("cargo:rustc-link-lib=dylib=lightpanda");
    // Explicit install path stays on the binary; otherwise ld.so uses the
    // server's default search (the point of not shipping a copy).
    if found.rpath {
        add_rpath(&found.dir);
    }
    add_origin_rpath();
}

struct SystemLib {
    dir: PathBuf,
    rpath: bool,
}

fn find_system_lib() -> Result<SystemLib, String> {
    if let Ok(dir) = env::var("LIGHTPANDA_LIB_DIR") {
        let dir = PathBuf::from(dir);
        if dir_has_lib(&dir) {
            return Ok(SystemLib { dir, rpath: true });
        }
        return Err(format!(
            "LIGHTPANDA_LIB_DIR={} has no liblightpanda",
            dir.display()
        ));
    }

    if let Some(dir) = pkg_config_lib_dir() {
        return Ok(SystemLib { dir, rpath: false });
    }

    if let Ok(prefix) = env::var("LIGHTPANDA_PREFIX") {
        let dir = PathBuf::from(prefix).join("lib");
        if dir_has_lib(&dir) {
            return Ok(SystemLib { dir, rpath: true });
        }
    }

    for dir in system_lib_dirs() {
        if dir_has_lib(&dir) {
            return Ok(SystemLib { dir, rpath: false });
        }
    }

    if let Some(dir) = ldconfig_lib_dir() {
        return Ok(SystemLib { dir, rpath: false });
    }

    Err("liblightpanda.so not found (LIGHTPANDA_LIB_DIR / pkg-config / /usr/lib)".into())
}

fn system_lib_dirs() -> Vec<PathBuf> {
    let mut dirs = vec![
        PathBuf::from("/usr/local/lib"),
        PathBuf::from("/usr/lib"),
        PathBuf::from("/opt/lightpanda/lib"),
        PathBuf::from("/opt/wisp/lib"),
    ];
    if cfg!(target_arch = "x86_64") {
        dirs.push(PathBuf::from("/usr/lib/x86_64-linux-gnu"));
        dirs.push(PathBuf::from("/usr/lib64"));
    } else if cfg!(target_arch = "aarch64") {
        dirs.push(PathBuf::from("/usr/lib/aarch64-linux-gnu"));
    }
    if let Ok(home) = env::var("HOME") {
        dirs.push(PathBuf::from(home).join(".local/lib"));
    }
    dirs
}

fn pkg_config_lib_dir() -> Option<PathBuf> {
    let out = Command::new("pkg-config")
        .args(["--libs-only-L", "lightpanda"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    for part in stdout.split_whitespace() {
        if let Some(dir) = part.strip_prefix("-L") {
            let dir = PathBuf::from(dir);
            if dir_has_lib(&dir) {
                return Some(dir);
            }
        }
    }
    None
}

fn ldconfig_lib_dir() -> Option<PathBuf> {
    let out = Command::new("ldconfig").arg("-p").output().ok()?;
    if !out.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    for line in stdout.lines() {
        if !line.contains("liblightpanda.so") {
            continue;
        }
        if let Some((_, path)) = line.rsplit_once(" => ") {
            let path = Path::new(path.trim());
            if path.is_file() {
                return path.parent().map(Path::to_path_buf);
            }
        }
    }
    None
}

fn add_rpath(dir: &Path) {
    if cfg!(target_os = "macos") {
        println!("cargo:rustc-link-arg=-Wl,-rpath,{}", dir.display());
    } else if cfg!(unix) {
        println!("cargo:rustc-link-arg=-Wl,-rpath,{}", dir.display());
    }
}

fn add_origin_rpath() {
    if cfg!(target_os = "macos") {
        println!("cargo:rustc-link-arg=-Wl,-rpath,@loader_path");
    } else if cfg!(unix) {
        println!("cargo:rustc-link-arg=-Wl,-rpath,$ORIGIN");
    }
}

fn skip_native() -> bool {
    env::var("DOCS_RS").is_ok() || env::var("LIGHTPANDA_SKIP_BUILD").is_ok_and(|v| v != "0")
}

fn resolve_lib_dir() -> PathBuf {
    if let Ok(dir) = env::var("LIGHTPANDA_LIB_DIR") {
        return PathBuf::from(dir);
    }

    let force_source = env::var("LIGHTPANDA_FORCE_SOURCE").is_ok_and(|v| v != "0");
    if !force_source {
        match download_prebuilt() {
            Ok(dir) => return dir,
            Err(err) => {
                println!("cargo:warning=prebuilt Lightpanda download skipped: {err}");
            }
        }
    }

    if cfg!(target_os = "windows") && !force_source {
        panic!(
            "Lightpanda has no native Windows engine (no official V8).\n\
             Use WSL, Linux, or macOS, or set LIGHTPANDA_LIB_DIR if you have a library."
        );
    }

    if repo_root().join("build.zig").is_file() {
        return build_with_zig();
    }

    panic!(
        "Lightpanda shared library not found.\n\
         \n\
         Published crate users: create a GitHub Release tagged {tag} with\n\
         lightpanda-{{arch}}-{{os}}.zip (see .github/workflows/sdk-lib.yml),\n\
         or set LIGHTPANDA_LIB_DIR / LIGHTPANDA_DOWNLOAD_BASE.\n\
         \n\
         In this repo: install Zig and run `zig build lib`, or set LIGHTPANDA_FORCE_SOURCE=1.\n\
         Native Windows is not supported (no upstream V8). Use Linux, macOS, or WSL.",
        tag = sdk_tag()
    );
}

fn sdk_tag() -> String {
    env::var("LIGHTPANDA_SDK_TAG").unwrap_or_else(|_| format!("sdk-v{}", env!("CARGO_PKG_VERSION")))
}

fn download_base() -> Result<String, String> {
    if let Ok(base) = env::var("LIGHTPANDA_DOWNLOAD_BASE") {
        return Ok(base.trim_end_matches('/').to_string());
    }
    let repo = env!("CARGO_PKG_REPOSITORY").trim_end_matches('/');
    if repo.is_empty() {
        return Err("CARGO_PKG_REPOSITORY is empty".into());
    }
    Ok(format!("{repo}/releases/download"))
}

fn host_os_arch() -> Result<(&'static str, &'static str), String> {
    let os = if cfg!(target_os = "linux") {
        "linux"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(target_os = "windows") {
        return Err(
            "no native Windows engine (upstream Lightpanda / V8). Use WSL, Linux, or macOS".into(),
        );
    } else {
        return Err(env::var("CARGO_CFG_TARGET_OS").unwrap_or_else(|_| "unknown-os".into()));
    };

    let arch = if cfg!(target_arch = "x86_64") {
        "x86_64"
    } else if cfg!(target_arch = "aarch64") {
        "aarch64"
    } else {
        return Err(env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_else(|_| "unknown-arch".into()));
    };
    Ok((os, arch))
}

fn download_prebuilt() -> Result<PathBuf, String> {
    let (os, arch) = host_os_arch()?;
    let tag = sdk_tag();
    let name = format!("lightpanda-{arch}-{os}");
    let cache = cache_dir()?.join(&tag).join(&name);
    if find_link_dir(&cache).is_some() {
        return find_link_dir(&cache).ok_or_else(|| "cache missing lib".into());
    }

    let url = format!("{}/{tag}/{name}.zip", download_base()?);
    fs::create_dir_all(&cache).map_err(|e| format!("create cache: {e}"))?;
    let zip_path = cache.join(format!("{name}.zip"));
    println!("cargo:warning=downloading {url}");
    run_curl(&url, &zip_path)?;
    extract_zip(&zip_path, &cache)?;
    let _ = fs::remove_file(&zip_path);

    find_link_dir(&cache).ok_or_else(|| {
        format!("downloaded {url} but did not find liblightpanda.so/.dylib or lightpanda.lib")
    })
}

fn cache_dir() -> Result<PathBuf, String> {
    if let Ok(dir) = env::var("LIGHTPANDA_CACHE_DIR") {
        return Ok(PathBuf::from(dir));
    }
    let base = if let Ok(dir) = env::var("LOCALAPPDATA") {
        PathBuf::from(dir)
    } else if let Ok(dir) = env::var("XDG_CACHE_HOME") {
        PathBuf::from(dir)
    } else if let Ok(home) = env::var("HOME") {
        PathBuf::from(home).join(".cache")
    } else {
        return Err("no cache directory".into());
    };
    Ok(base.join("lightpanda-sdk"))
}

fn find_link_dir(root: &Path) -> Option<PathBuf> {
    if dir_has_lib(root) {
        return Some(root.to_path_buf());
    }
    let entries = fs::read_dir(root).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() && dir_has_lib(&path) {
            return Some(path);
        }
    }
    None
}

fn dir_has_lib(dir: &Path) -> bool {
    dir.join("liblightpanda.so").is_file()
        || dir.join("liblightpanda.dylib").is_file()
        || dir.join("lightpanda.lib").is_file()
        || dir.join("lightpanda.dll").is_file()
}

fn run_curl(url: &str, dest: &Path) -> Result<(), String> {
    let curl = if cfg!(windows) { "curl.exe" } else { "curl" };
    let status = Command::new(curl)
        .args(["-fL", "--retry", "3", "--retry-delay", "2", "-o"])
        .arg(dest)
        .arg(url)
        .status()
        .map_err(|e| format!("run {curl}: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        let _ = fs::remove_file(dest);
        Err(format!("{curl} failed ({status}) for {url}"))
    }
}

fn extract_zip(zip: &Path, dest: &Path) -> Result<(), String> {
    let status = Command::new("tar")
        .args(["-xf"])
        .arg(zip)
        .arg("-C")
        .arg(dest)
        .status()
        .map_err(|e| format!("run tar: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("tar -xf failed ({status})"))
    }
}

fn repo_root() -> PathBuf {
    PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap())
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

fn zig_optimize() -> String {
    if let Ok(v) = env::var("LIGHTPANDA_ZIG_OPTIMIZE") {
        if !v.is_empty() {
            return v;
        }
    }
    // Ship path: same mode as `make build` / the Lightpanda CLI.
    // Debug Zig is not the crate default — set LIGHTPANDA_ZIG_OPTIMIZE=Debug.
    "ReleaseFast".into()
}

fn build_with_zig() -> PathBuf {
    let repo = repo_root();
    let optimize = zig_optimize();

    let status = Command::new("zig")
        .current_dir(&repo)
        .args(["build", "lib", &format!("-Doptimize={optimize}")])
        .status();

    match status {
        Ok(s) if s.success() => {}
        Ok(s) => panic!(
            "zig build lib failed ({s}). Install Zig and run `make download-v8`, or set LIGHTPANDA_LIB_DIR."
        ),
        Err(err) => panic!(
            "could not run zig ({err}). Install Zig, set LIGHTPANDA_LIB_DIR, or publish sdk-v* release zips."
        ),
    }

    let out = repo.join("zig-out").join("lib");
    if !out.is_dir() {
        panic!("zig build lib did not produce {}", out.display());
    }
    strip_lib(&out.join(lib_file_name()));
    out
}

fn lib_file_name() -> &'static str {
    if cfg!(windows) {
        "lightpanda.dll"
    } else if cfg!(target_os = "macos") {
        "liblightpanda.dylib"
    } else {
        "liblightpanda.so"
    }
}

/// Drop DWARF / local symbols. Never `--strip-all` on a dylib (kills exports).
fn strip_lib(path: &Path) {
    if !path.is_file() {
        return;
    }
    let mut cmd = if cfg!(target_os = "macos") {
        let mut c = Command::new("strip");
        c.args(["-x", "-S"]).arg(path);
        c
    } else if cfg!(unix) {
        let mut c = Command::new("strip");
        c.arg("--strip-unneeded").arg(path);
        c
    } else {
        return;
    };
    match cmd.status() {
        Ok(s) if s.success() => {}
        Ok(s) => println!("cargo:warning=strip {} failed ({s})", path.display()),
        Err(err) => println!("cargo:warning=strip {}: {err}", path.display()),
    }
}

fn install_lib(src: &Path, dest: &Path) {
    if fs::copy(src, dest).is_ok() && dest != src {
        strip_lib(dest);
    }
}

fn copy_runtime_lib(lib_dir: &Path) {
    let names = if cfg!(windows) {
        &["lightpanda.dll"][..]
    } else if cfg!(target_os = "macos") {
        &["liblightpanda.dylib"][..]
    } else {
        &["liblightpanda.so"][..]
    };

    let mut src_dir = lib_dir.to_path_buf();
    if cfg!(windows) && !src_dir.join("lightpanda.dll").is_file() {
        src_dir = lib_dir.parent().unwrap_or(lib_dir).join("bin");
    }

    let dest_dir = rustc_link_output_dir();
    let dests = [
        dest_dir.clone(),
        dest_dir.join("examples"),
        dest_dir.join("deps"),
    ];

    for dest_dir in &dests {
        let _ = fs::create_dir_all(dest_dir);

        for name in names {
            let src = src_dir.join(name);
            if src.is_file() {
                install_lib(&src, &dest_dir.join(name));
            }
            if cfg!(windows) {
                if let Some(parent) = lib_dir.parent() {
                    let bin = parent.join("bin").join(name);
                    if bin.is_file() {
                        install_lib(&bin, &dest_dir.join(name));
                    }
                }
            }
            if src_dir.join(name).is_file() {
                continue;
            }
            if let Ok(read) = fs::read_dir(lib_dir) {
                for entry in read.flatten() {
                    let nested = entry.path().join(name);
                    if nested.is_file() {
                        install_lib(&nested, &dest_dir.join(name));
                    }
                }
            }
        }
    }
}

fn rustc_link_output_dir() -> PathBuf {
    PathBuf::from(env::var("OUT_DIR").unwrap()).join("../../..")
}
