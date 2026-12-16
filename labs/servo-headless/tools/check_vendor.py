#!/usr/bin/env python3
"""Audit the two Servo insertions against the pinned upstream .crate, without extraction."""
import difflib
import hashlib
from pathlib import Path
import sys
import tarfile

sha = "834bd68f32a2e2e0f1469062b6e9470056309fa0d8ab7b0ee9e92e40d514ebb7"
package = "servo-net-traits-0.9.0"
vendor = Path(__file__).resolve().parents[3] / "vendor" / "servo-net-traits"
if len(sys.argv) != 2:
    raise SystemExit(f"usage: {sys.argv[0]} PATH/TO/{package}.crate")
path = Path(sys.argv[1])
if hashlib.sha256(path.read_bytes()).hexdigest() != sha:
    raise SystemExit("unexpected archive SHA-256")

sources = {}
with tarfile.open(path, "r:gz") as archive:
    for item in archive:
        rel = Path(item.name).relative_to(package)
        if not item.isfile() or rel.parent not in (Path("."), Path("fetch")):
            continue
        if rel.suffix == ".rs" or rel.name == "Cargo.toml":
            sources[rel] = archive.extractfile(item).read()
actual = {p.relative_to(vendor) for p in vendor.rglob("*.rs")} | {Path("Cargo.toml")}
if actual != sources.keys():
    raise SystemExit("vendored source file list differs")
modified = set()
for name, data in sorted(sources.items()):
    local = (vendor / name).read_bytes()
    if data == local:
        continue
    modified.add(str(name))
    before = data.decode().splitlines(keepends=True)
    after = local.decode().splitlines(keepends=True)
    changes = list(difflib.unified_diff(before, after, "upstream/"+str(name), "wisp/"+str(name)))
    if name.suffix == ".rs" and (sum(line.startswith("@@") for line in changes) != 1
                                or any(line.startswith("-") for line in changes[2:])):
        raise SystemExit(f"expected one insertion only: {name}")
    sys.stdout.writelines(changes)
if modified != {"lib.rs", "request.rs", "Cargo.toml"}:
    raise SystemExit(f"unexpected delta: {modified}")
print(f"Verified {len(actual)-1} Rust files; 2 localized insertions; upstream SHA-256 {sha}",file=sys.stderr)
