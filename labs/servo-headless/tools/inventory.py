#!/usr/bin/env python3
"""Read the frozen checkout and its all-feature rustdoc HTML. Emit a compact migration index."""
import re
import sys
from pathlib import Path
from collections import defaultdict

root, doc = map(Path, sys.argv[1:])
sdk = root / "sdk/lightpanda"
source = sdk / "src"


def symbols(path, pattern):
    names = {}
    for n, line in enumerate(path.read_text().splitlines(), 1):
        match = re.search(pattern, line)
        if match:
            names[match[1]] = n
    return names


decl = symbols(source / "lib.rs", r"^\s+pub fn (lp_\w+)\(")
header = symbols(sdk / "include/lightpanda.h", r"\b(lp_\w+)\(")
zig = symbols(root / "src/embed.zig", r"^export fn (lp_\w+)\(")
calls = defaultdict(list)
for path in sorted(source.rglob("*.rs")):
    caller = None
    for n, line in enumerate(path.read_text().splitlines(), 1):
        fn = re.search(r"^\s*(?:pub(?:\(crate\))? )?(?:unsafe )?fn (\w+)", line)
        if fn:
            caller = fn[1]
        for name in re.findall(r"\bsys::(lp_\w+)\b", line):
            calls[name].append(f"{path.relative_to(source)}:{n} {caller}")
if len(decl) != 85 or decl.keys() != zig.keys() or calls.keys() - decl.keys():
    raise SystemExit("baseline ABI changed")

print("# Frozen SDK migration index — ebf652542")
print("\nNames only, not an implementation checklist. The retired SDK is not a fallback.")
print("Direct Rust call sites, not transitive callers. Line numbers refer to the frozen tree.")
print("\n## 85 FFI declarations\n")
print("| Symbol | lib.rs | lightpanda.h | embed.zig | SDK caller (src/) |")
print("| --- | ---: | ---: | ---: | --- |")
for name, line in sorted(decl.items()):
    print(f"| `{name}` | {line} | {header.get(name, '—')} | {zig[name]} | {', '.join(calls[name]) or 'not called directly'} |")
print("\n## Public surface\n")
print("All-feature rustdoc items and inherent methods. Excludes private items and blanket trait methods.\n")
print("| Kind | Path | Methods / fields / variants |")
print("| --- | --- | --- |")
items = re.findall(r'href="([\w/]+\.\w+\.html)"', (doc / "all.html").read_text())
total = 0
for file in sorted(set(items)):
    path = Path(file)
    kind, name, _ = path.name.split(".")
    full = "::".join((*path.parent.parts, name))
    html = (doc / file).read_text().split('id="trait-implementations"')[0]
    members = set(re.findall(r'id="(?:method|tymethod|variant|structfield|associatedconstant)\.(\w+)"', html))
    total += len(members)
    print(f"| {kind} | `{full}` | {', '.join(sorted(members)) or '—'} |")
if len(set(items)) < 80 or total < 500:
    raise SystemExit("incomplete rustdoc index")
print(f"\n{len(set(items))} public items; {total} named members; {len(calls)} distinct FFI references.")
