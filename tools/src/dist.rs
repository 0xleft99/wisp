//! Assemble reviewable Rust source packages. Nested manifests become inert
//! templates until Cargo builds the package in the application's OUT_DIR.
use super::*;

fn copy(src: &Path, dst: &Path) -> Result<()> {
    if src.is_symlink() {
        return Err(format!("unexpected symlink: {}", src.display()).into());
    }
    if src.is_dir() {
        fs::create_dir_all(dst)?;
        for entry in fs::read_dir(src)? {
            let e = entry?;
            copy(&e.path(), &dst.join(e.file_name()))?;
        }
    } else {
        fs::create_dir_all(dst.parent().unwrap())?;
        fs::copy(src, dst)?;
    }
    Ok(())
}
fn edit(path: &Path, before: &str, after: &str) -> Result<()> {
    let text = fs::read_to_string(path)?;
    if !text.contains(before) {
        return Err(format!("stale release rule: {}: {before}", path.display()).into());
    }
    fs::write(path, text.replace(before, after))?;
    Ok(())
}
fn lock(dir: &Path) -> Result<()> {
    if !Command::new(env!("CARGO"))
        .current_dir(dir)
        .args(["update", "--workspace", "--offline"])
        .status()?
        .success()
    {
        return Err("could not lock release workspace; cache dependencies first".into());
    }
    Ok(())
}
pub fn assemble(root: &Path, cache: &Path, fetch: bool) -> Result<()> {
    let dist = root.join("dist");
    if dist.try_exists()? || dist.is_symlink() {
        return Err("dist exists; move it aside before rebuilding".into());
    }
    let tmp = tempfile::tempdir_in(cache)?;
    let stage = tmp.path().join("dist");
    let sdk = stage.join("wisp-browser");
    let derive = stage.join("wisp-browser-derive");
    let engine = sdk.join("engine");
    let release = root.join("release");
    let base = fs::read_to_string(root.join("Cargo.toml"))?;
    let version = base
        .lines()
        .find_map(|s| s.strip_prefix("version = \""))
        .and_then(|s| s.strip_suffix('"'))
        .ok_or("workspace version")?;
    copy(&root.join("crates/wisp-derive/src"), &derive.join("src"))?;
    let manifest = fs::read_to_string(root.join("crates/wisp-derive/Cargo.toml"))?;
    let (_, deps) = manifest.split_once("[lib]").ok_or("derive manifest")?;
    fs::write(
        derive.join("Cargo.toml"),
        format!(
            r#"[package]
name = "wisp-browser-derive"
version = "{version}"
edition = "2024"
license = "AGPL-3.0-only"
description = "Typed Extract derive for the wisp-browser Servo SDK"
repository = "https://github.com/0xleft99/wisp"
readme = "README.md"

[lib]{deps}"#
        ),
    )?;
    fs::write(
        derive.join("README.md"),
        "## Wisp Extract derive\n\nUse `cargo add wisp-browser`; the SDK re-exports `wisp::Extract`.\n",
    )?;
    copy(&root.join("LICENSE"), &derive.join("LICENSE"))?;
    fs::write(
        stage.join("Cargo.toml"),
        "[workspace]\nresolver = \"3\"\nmembers = [\"wisp-browser\", \"wisp-browser-derive\"]\n",
    )?;
    fs::create_dir_all(&engine)?;
    for f in ["LICENSE", "LICENSING.md", "README.md"] {
        copy(&root.join(f), &sdk.join(f))?;
    }
    copy(&release.join("build.rs"), &sdk.join("build.rs"))?;
    fs::write(
        sdk.join("Cargo.toml"),
        fs::read_to_string(release.join("browser.toml"))?.replace("@VERSION@", version),
    )?;
    copy(&root.join("crates/wisp/src"), &sdk.join("src"))?;
    edit(
        &sdk.join("src/lib.rs"),
        "../../../README.md",
        "../README.md",
    )?;
    copy(&root.join("crates/wisp/tests"), &sdk.join("tests"))?;
    copy(
        &root.join("crates/wisp-core/src"),
        &sdk.join("src/wisp_core"),
    )?;
    fs::rename(
        sdk.join("src/wisp_core/lib.rs"),
        sdk.join("src/wisp_core/mod.rs"),
    )?;
    copy(
        &root.join("crates/wisp-runtime/src/contract.rs"),
        &sdk.join("src/contract.rs"),
    )?;
    copy(
        &root.join(".agents/skills/wisp/SKILL.md"),
        &sdk.join("SDK.md"),
    )?;
    edit(
        &sdk.join("SDK.md"),
        "(../../../crates/",
        "(https://github.com/0xleft99/wisp/blob/main/crates/",
    )?;
    edit(
        &sdk.join("LICENSING.md"),
        "(vendor/servo-net-traits/",
        "(engine/vendor/servo-net-traits/",
    )?;
    edit(
        &sdk.join("LICENSING.md"),
        "(vendor/kernel/README.md)",
        "(engine/overlays/README.md)",
    )?;
    copy(&release.join("client.rs"), &sdk.join("src/wisp_runtime.rs"))?;
    edit(
        &sdk.join("src/lib.rs"),
        "mod api;",
        "mod wisp_core;\nmod wisp_runtime;\n#[doc(hidden)]\npub use wisp_runtime::{worker as __worker,block as __block};\nmod api;",
    )?;
    edit(
        &sdk.join("src/lib.rs"),
        "../../../.agents/skills/wisp/SKILL.md",
        "../SDK.md",
    )?;
    edit(
        &sdk.join("src/task.rs"),
        "use wisp_core::Result;",
        "use crate::{Result,wisp_runtime};",
    )?;
    edit(
        &sdk.join("src/bin/wisp-worker.rs"),
        "wisp_runtime::worker",
        "wisp::__worker",
    )?;
    edit(
        &sdk.join("tests/async.rs"),
        "use wisp_runtime::block;",
        "use wisp::__block as block;",
    )?;
    for name in ["business", "business_async"] {
        edit(
            &sdk.join(format!("tests/{name}.rs")),
            "wisp_runtime::block",
            "wisp::__block",
        )?;
    }
    for name in ["core", "runtime", "navigation", "servo", "plane", "raster"] {
        let dir = format!("crates/wisp-{name}");
        for part in ["src", "Cargo.toml"] {
            copy(&root.join(&dir).join(part), &engine.join(&dir).join(part))?;
        }
    }
    copy(
        &root.join("vendor/servo-net-traits"),
        &engine.join("vendor/servo-net-traits"),
    )?;
    copy(
        &cache.join("kernel-0.9.0"),
        &engine.join("overlays/kernel-0.9.0"),
    )?;
    copy(
        &root.join("vendor/kernel/README.md"),
        &engine.join("overlays/README.md"),
    )?;
    let alloc = engine.join("vendor/servo-allocator");
    let pin = "2da04114f53058c0df1a769beab033eb8e4a2981d23dcd6bade39914f048394e";
    extract(
        "servo-allocator",
        &archive(cache, "servo-allocator", pin, fetch)?,
        &alloc,
    )?;
    patch(
        &alloc,
        &fs::read_to_string(release.join("allocator.patch"))?,
    )?;
    let runtime = engine.join("crates/wisp-runtime");
    copy(&release.join("engine.rs"), &runtime.join("src/ffi.rs"))?;
    let mut lib = fs::OpenOptions::new()
        .append(true)
        .open(runtime.join("src/lib.rs"))?;
    writeln!(lib, "\nmod ffi;")?;
    let mut manifest = fs::OpenOptions::new()
        .append(true)
        .open(runtime.join("Cargo.toml"))?;
    writeln!(
        manifest,
        "\nservo-default-resources = \"=0.9.0\"\nservo-embedder-traits = \"=0.9.0\"\n\n[lib]\ncrate-type = [\"staticlib\"]"
    )?;
    let mut manifest = base
        .replace(".wisp/kernel-0.9.0", "overlays/kernel-0.9.0")
        .replace("\"crates/wisp-derive\", ", "")
        .replace("\"crates/wisp\", ", "")
        .replace(", \"labs/servo-headless\"", "")
        .replace("\"tools\"", "\"vendor/servo-allocator\"")
        .replace(
            "default-members = [\"crates/wisp\"]",
            "default-members = [\"crates/wisp-runtime\"]",
        )
        .replace(
            "[patch.crates-io]",
            "[patch.crates-io]\nservo-allocator = { path = \"vendor/servo-allocator\" }",
        );
    manifest.push_str("\n[profile.release.package.servo-default-resources]\ncodegen-units = 1\n");
    fs::write(engine.join("Cargo.toml"), manifest)?;
    copy(&root.join("Cargo.lock"), &engine.join("Cargo.lock"))?;
    lock(&engine)?;
    for p in tree(&engine)?.keys() {
        if p.ends_with("Cargo.toml") || p.ends_with("Cargo.lock") {
            let from = engine.join(p);
            fs::rename(&from, from.with_added_extension("in"))?;
        }
    }
    copy(&root.join("Cargo.lock"), &stage.join("Cargo.lock"))?;
    lock(&stage)?;
    fs::rename(stage, dist)?;
    println!("Prepared wisp-browser and wisp-browser-derive {version}");
    Ok(())
}
