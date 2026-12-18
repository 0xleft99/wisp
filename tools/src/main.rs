//! Materialize only the pinned Servo build inputs. Never modify Cargo's registry.
mod dist;
use flate2::read::GzDecoder;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    env, fs,
    io::{self, Write},
    path::{Component, Path, PathBuf},
    process::{Command, Stdio},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const PINS: &[(&str, &str)] = &[
    (
        "servo-pixels",
        "4de373d5b338dfb3023d69f2355e80b0545e94fcc1a9ac53f5d3830a868276d5",
    ),
    (
        "servo-paint-api",
        "a28fc8cde8cb0e5fab88cda84bdc0b94ab0d3127decf91af9ecd6b8755dfbbf5",
    ),
    (
        "servo-net",
        "4e4a81cdfd98a2462d0aa61223048c4a33cced3839b14f63034b988c8173456f",
    ),
    (
        "servo-paint",
        "3064ec11d6b5f140d12acfc96b5eee186ec23a1c59b8b3c13a23df59354c11d8",
    ),
];
const OBSERVER: &str = "834bd68f32a2e2e0f1469062b6e9470056309fa0d8ab7b0ee9e92e40d514ebb7";

fn hash(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}

fn archive(cache: &Path, name: &str, pin: &str, fetch: bool) -> Result<Vec<u8>> {
    let file = format!("{name}-0.9.0.crate");
    let local = cache.join(&file);
    if local.is_symlink() {
        return Err("symlinked crate archive".into());
    }
    if local.try_exists()? {
        let data = fs::read(&local)?;
        if hash(&data) != pin {
            return Err(format!("corrupt cache: {}", local.display()).into());
        }
        return Ok(data);
    }
    let home = env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|| env::home_dir().map(|p| p.join(".cargo")))
        .ok_or("missing Cargo home")?;
    if let Ok(entries) = fs::read_dir(home.join("registry/cache")) {
        for entry in entries {
            if let Ok(bytes) = fs::read(entry?.path().join(&file))
                && hash(&bytes) == pin
            {
                return Ok(bytes);
            }
        }
    }
    if !fetch {
        return Err(format!("no verified {file} cached; rerun with --fetch").into());
    }
    let data = ureq::get(format!("https://static.crates.io/crates/{name}/{file}"))
        .call()?
        .body_mut()
        .read_to_vec()?;
    if hash(&data) != pin {
        return Err(format!("SHA-256 mismatch: {file}").into());
    }
    let mut tmp = tempfile::NamedTempFile::new_in(cache)?;
    tmp.write_all(&data)?;
    tmp.persist_noclobber(local)?;
    Ok(data)
}

fn extract(name: &str, bytes: &[u8], dir: &Path) -> Result<()> {
    fs::create_dir(dir)?;
    let mut source = tar::Archive::new(GzDecoder::new(bytes));
    for entry in source.entries()? {
        let mut file = entry?;
        if !file.header().entry_type().is_file() {
            continue;
        }
        let path = file.path()?.into_owned();
        let rel = path.strip_prefix(format!("{name}-0.9.0"))?;
        if !rel.components().all(|c| matches!(c, Component::Normal(_))) {
            return Err("invalid archive path".into());
        }
        if rel.starts_with("tests")
            || rel.starts_with("benches")
            || !(rel.extension().is_some_and(|s| s == "rs")
                || rel == Path::new("Cargo.toml")
                || rel == Path::new("resources/rippy.png"))
        {
            continue;
        }
        let to = dir.join(rel);
        fs::create_dir_all(to.parent().unwrap())?;
        io::copy(&mut file, &mut fs::File::create_new(to)?)?;
    }
    Ok(())
}

fn patch(dir: &Path, diff: &str) -> Result<()> {
    // The tracked diffs omit the single space on empty context lines.
    let mut cmd = Command::new("patch")
        .args(["-s", "-f", "-p1", "-F0"])
        .current_dir(dir)
        .stdin(Stdio::piped())
        .spawn()?;
    let mut input = cmd.stdin.take().unwrap();
    let written = diff
        .lines()
        .try_for_each(|line| writeln!(input, "{}", if line.is_empty() { " " } else { line }));
    drop(input);
    if !cmd.wait()?.success() {
        return Err(format!("patch failed for {}", dir.display()).into());
    }
    written?;
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.extension().is_some_and(|s| s == "orig") {
            fs::remove_file(path)?
        }
    }
    let path = dir.join("Cargo.toml");
    let mut text = fs::read_to_string(&path)?;
    for (a, b) in [
        ("[[test]]", "[dependencies."),
        ("[dev-dependencies.", "[lints.clippy]"),
    ] {
        if let Some(i) = text.find(a) {
            let end = text[i..]
                .find(b)
                .ok_or("unexpected upstream manifest layout")?;
            text.replace_range(i..i + end, "");
        }
    }
    fs::write(path, text)?;
    Ok(())
}

fn tree(dir: &Path) -> Result<BTreeMap<PathBuf, String>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![dir.to_owned()];
    while let Some(p) = stack.pop() {
        if p.is_symlink() {
            return Err(format!("unexpected symlink {}", p.display()).into());
        }
        if p.is_dir() {
            for item in fs::read_dir(p)? {
                stack.push(item?.path())
            }
        } else if p.is_file() {
            out.insert(p.strip_prefix(dir)?.to_owned(), hash(&fs::read(p)?));
        } else {
            return Err("unexpected build input".into());
        }
    }
    Ok(out)
}

fn publish(stage: &Path, dest: &Path) -> Result<()> {
    let expected = tree(stage)?;
    if dest.is_symlink() {
        return Err("refusing a symlinked output".into());
    }
    if !dest.try_exists()? {
        fs::rename(stage, dest)?
    }
    if tree(dest)? != expected {
        return Err(format!(
            "{} differs; move it aside before rebuilding",
            dest.display()
        )
        .into());
    }
    println!("verified {} files in {}", expected.len(), dest.display());
    Ok(())
}

fn audit(root: &Path, cache: &Path, fetch: bool) -> Result<()> {
    let name = "servo-net-traits";
    let temp = tempfile::tempdir_in(cache)?;
    let src = temp.path().join(name);
    extract(name, &archive(cache, name, OBSERVER, fetch)?, &src)?;
    let local = root.join("vendor").join(name);
    let mut actual = tree(&local)?;
    actual.remove(Path::new("README.md"));
    let expected = tree(&src)?;
    if actual.keys().ne(expected.keys()) {
        return Err("observer source list differs".into());
    }
    let mut changed = Vec::new();
    for (p, h) in expected {
        if actual[&p] != h {
            println!("{}", p.display());
            let diff = Command::new("diff")
                .arg("-u")
                .arg(src.join(&p))
                .arg(local.join(&p))
                .output()?;
            if diff.status.code() != Some(1) {
                return Err("cannot compare sources".into());
            }
            let lines = std::str::from_utf8(&diff.stdout)?;
            if p.extension().is_some_and(|e| e == "rs")
                && (lines.lines().filter(|s| s.starts_with("@@")).count() != 1
                    || lines.lines().skip(2).any(|s| s.starts_with('-')))
            {
                return Err(format!("expected one insertion: {}", p.display()).into());
            }
            print!("{lines}");
            changed.push(p);
        }
    }
    if changed != ["Cargo.toml", "lib.rs", "request.rs"].map(PathBuf::from) {
        return Err("unexpected observer delta".into());
    }
    Ok(())
}

fn main() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut args = env::args().skip(1);
    let cmd = args.next().unwrap_or_default();
    let fetch = match args.next().as_deref() {
        None => false,
        Some("--fetch") => true,
        _ => return Err("expected --fetch or no flags".into()),
    };
    if args.next().is_some() {
        return Err("too many arguments".into());
    }
    if cmd != "prepare" && cmd != "audit" && cmd != "dist" {
        return Err("usage: wisp-tools prepare|audit|dist [--fetch]".into());
    }
    let cache = root.join(".wisp");
    if cache.is_symlink() {
        return Err("refusing a symlinked cache".into());
    }
    fs::create_dir_all(&cache)?;
    if cmd == "audit" {
        return audit(root, &cache, fetch);
    }
    let temp = tempfile::tempdir_in(&cache)?;
    let stage = temp.path().join("src");
    fs::create_dir(&stage)?;
    for &(name, pin) in PINS {
        let dir = stage.join(name);
        extract(name, &archive(&cache, name, pin, fetch)?, &dir)?;
        patch(
            &dir,
            &fs::read_to_string(root.join(format!("vendor/kernel/{name}.patch")))?,
        )?;
    }
    publish(&stage, &cache.join("kernel-0.9.0"))?;
    if cmd == "dist" {
        dist::assemble(root, &cache, fetch)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_archives_must_match_the_pin() -> Result<()> {
        let temp = tempfile::tempdir()?;
        fs::write(temp.path().join("fixture-0.9.0.crate"), b"valid")?;
        assert_eq!(
            archive(temp.path(), "fixture", &hash(b"valid"), false)?,
            b"valid"
        );
        assert!(archive(temp.path(), "fixture", &hash(b"different"), false).is_err());
        Ok(())
    }
    #[test]
    fn rejects_modified_tree_and_keeps_changes() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let dst = temp.path().join("out");
        let src = temp.path().join("src");
        for _ in 0..2 {
            fs::create_dir_all(&src)?;
            fs::write(src.join("input"), "original")?;
            publish(&src, &dst)?;
        }
        fs::write(dst.join("input"), "local")?;
        assert!(publish(&src, &dst).is_err());
        assert_eq!(fs::read_to_string(dst.join("input"))?, "local");
        Ok(())
    }
    #[cfg(unix)]
    #[test]
    fn rejects_symlinks() -> Result<()> {
        let t = tempfile::tempdir()?;
        std::os::unix::fs::symlink(t.path(), t.path().join("cycle"))?;
        assert!(tree(t.path()).is_err());
        Ok(())
    }
}
