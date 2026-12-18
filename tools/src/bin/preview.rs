//! Add two packaged crates to a disposable Cargo directory source for a
//! pre-publication consumer test. No active registry config is written.
use flate2::read::GzDecoder;
use sha2::{Digest, Sha256};
use std::{env, fs, io::Write, path::PathBuf};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = env::args_os()
        .skip(1)
        .map(PathBuf::from)
        .collect::<Vec<_>>();
    if args.len() != 3 {
        return Err("preview DIRECTORY DERIVE.crate BROWSER.crate".into());
    }
    for file in &args[1..] {
        let dir = args[0].join(file.file_stem().ok_or("no archive name")?);
        if dir.try_exists()? {
            return Err("preview already exists".into());
        }
        let data = fs::read(file)?;
        let hash = format!("{:x}", Sha256::digest(&data));
        let mut entries = tar::Archive::new(GzDecoder::new(&data[..]));
        let mut files = serde_json::Map::new();
        for entry in entries.entries()? {
            let mut item = entry?;
            if !item.header().entry_type().is_file() {
                return Err("unexpected archive entry".into());
            }
            let path = item.path()?.into_owned();
            let name = path
                .strip_prefix(file.file_stem().unwrap())?
                .to_str()
                .ok_or("invalid member")?;
            if !item.unpack_in(&args[0])? {
                return Err("bad member path".into());
            }
            files.insert(
                name.into(),
                format!("{:x}", Sha256::digest(fs::read(dir.join(name))?)).into(),
            );
        }
        if !dir.join("Cargo.toml").is_file() {
            return Err("missing manifest".into());
        }
        let mut dst = fs::File::create_new(dir.join(".cargo-checksum.json"))?;
        write!(dst, "{}", serde_json::json!({"files":files,"package":hash}))?;
        println!("{} {hash}", file.display());
    }
    Ok(())
}
