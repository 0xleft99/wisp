#!/bin/sh
# Restore tracked source into a NEW directory, never over an existing checkout.
set -eu
base=ebf652542445cf6e40d049f791072bf2e03b1b78
cd "$(git rev-parse --show-toplevel)"
test "$(git rev-parse "$base^{tree}")" = e71ba73fcf1877ee791297e95504a74fa5e6e1c7
mkdir -p .lp-cache
copy=$(mktemp -d .lp-cache/wisp-recovery.XXXXXXXX)
git archive -o "$copy/base.tar" "$base"
mkdir "$copy/source"
tar -xf "$copy/base.tar" -C "$copy/source"
# Rehash the original Git blobs and every restored file, including executable bits.
python3 - "$base" "$copy/source" <<'PY'
from hashlib import sha256
from pathlib import Path
import subprocess as sp, sys
base, dst = sys.argv[1], Path(sys.argv[2])
rows = sp.check_output(['git','ls-tree','-rz',base]).split(b'\0')[:-1]
blobs = sp.Popen(['git','cat-file','--batch'], stdin=sp.PIPE, stdout=sp.PIPE)
original, restored = sha256(), sha256()
for row in rows:
    info, name = row.split(b'\t',1)
    mode, kind, oid = info.split()
    if kind != b'blob': raise SystemExit('unexpected non-blob')
    blobs.stdin.write(oid+b'\n')
    blobs.stdin.flush()
    size = int(blobs.stdout.readline().split()[-1])
    data = blobs.stdout.read(size)
    if blobs.stdout.read(1) != b'\n': raise SystemExit('truncated git blob')
    file = dst / name.decode()
    if file.is_symlink() or bool(file.stat().st_mode & 0o111) != (mode == b'100755'):
        raise SystemExit('wrong file mode: '+str(file))
    for total, content in ((original,data),(restored,file.read_bytes())):
        total.update(mode+b'\0'+name+b'\0'+sha256(content).digest())
blobs.stdin.close()
if blobs.wait(): raise SystemExit('git cat-file failed')
print('base',base,'files',len(rows),'directory',dst.resolve())
print('original SHA256',original.hexdigest())
print('restored SHA256',restored.hexdigest())
if original.digest() != restored.digest(): raise SystemExit('recovery mismatch')
PY
