#!/usr/bin/env python3
"""Materialize the pinned Servo image/paint overlays without editing Cargo's cache."""
import argparse
import hashlib
import io
import os
from pathlib import Path
import subprocess
import tarfile
import tempfile
import urllib.request

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
PINS = {
    "servo-pixels": "4de373d5b338dfb3023d69f2355e80b0545e94fcc1a9ac53f5d3830a868276d5",
    "servo-paint-api": "a28fc8cde8cb0e5fab88cda84bdc0b94ab0d3127decf91af9ecd6b8755dfbbf5",
    "servo-net": "4e4a81cdfd98a2462d0aa61223048c4a33cced3839b14f63034b988c8173456f",
    "servo-paint": "3064ec11d6b5f140d12acfc96b5eee186ec23a1c59b8b3c13a23df59354c11d8",
}


def archive(package, digest, fetch):
    name = package + "-0.9.0.crate"
    cache = Path(os.environ.get("CARGO_HOME", Path.home()/".cargo")) / "registry/cache"
    for candidate in sorted(cache.glob("*/" + name)):
        data = candidate.read_bytes()
        if hashlib.sha256(data).hexdigest() == digest:
            return data
    if fetch:
        with urllib.request.urlopen(f"https://static.crates.io/crates/{package}/{name}", timeout=30) as src:
            data = src.read(2**20)
        if hashlib.sha256(data).hexdigest() == digest:
            return data
        raise SystemExit(f"archive checksum mismatch: {name}")
    raise SystemExit(f"no verified {name} in Cargo cache; rerun with --fetch")


def materialize(package, data, folder):
    folder.mkdir()
    with tarfile.open(fileobj=io.BytesIO(data), mode="r:gz") as tar:
        for item in tar:
            rel = Path(item.name).relative_to(package + "-0.9.0")
            if not item.isfile() or ".." in rel.parts or rel.parts[0] in ("tests", "benches"):
                continue
            if rel.suffix != ".rs" and str(rel) not in ("resources/rippy.png", "Cargo.toml"):
                continue
            target = folder/rel
            target.parent.mkdir(exist_ok=True, parents=True)
            target.write_bytes(tar.extractfile(item).read())
    # The tracked diffs omit the trailing space on empty context lines.
    lines = (HERE/(package+".patch")).read_bytes().splitlines(keepends=True)
    diff = b"".join(b" \n" if line == b"\n" else line for line in lines)
    subprocess.run(["patch", "-s", "-p1", "-F0"], cwd=folder, input=diff, check=True)
    for file in folder.glob("*.orig"):
        file.unlink()  # Only tool-generated backups in the private staging directory.
    manifest = folder/"Cargo.toml"
    source = manifest.read_text()
    # The locked runtime needs neither the registry test targets nor dev deps.
    if "[[test]]" in source:
        source = source[:source.index("[[test]]")] + source[source.index("[dependencies."):]
    if "[dev-dependencies." in source:
        source = source[:source.index("[dev-dependencies.")] + source[source.index("[lints.clippy]"):]
    manifest.write_text(source)


def tree(folder):
    result = {}
    for file in sorted(folder.rglob("*")):
        if file.is_symlink():
            raise SystemExit(f"unexpected symlink: {file}")
        if file.is_file():
            result[str(file.relative_to(folder))] = hashlib.sha256(file.read_bytes()).hexdigest()
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--fetch", action="store_true", help="allow verified crates.io downloads on a cold cache")
    args = parser.parse_args()
    cache = ROOT/".lp-cache"
    cache.mkdir(exist_ok=True)
    dest = cache/"kernel-0.9.0-planes"
    if cache.is_symlink() or dest.is_symlink():
        raise SystemExit("refusing symlinked output")
    with tempfile.TemporaryDirectory(dir=cache) as temp:
        stage = Path(temp)/"src"
        stage.mkdir()
        for package, sha in PINS.items():
            materialize(package, archive(package, sha, args.fetch), stage/package)
        expected = tree(stage)
        if not dest.exists():
            stage.rename(dest)
        if tree(dest) != expected:
            raise SystemExit("generated source differs; move .lp-cache/kernel-0.9.0-planes aside and retry")
        print("verified", len(expected), "build inputs in", dest)


if __name__ == "__main__":
    main()
