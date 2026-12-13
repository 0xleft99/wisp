#!/usr/bin/env bash
# Pack zig-out shared library into dist/sdk/lightpanda-{arch}-{os}.zip
set -euo pipefail

ARCH="${1:?arch (x86_64|aarch64)}"
OS="${2:?os (linux|macos|windows)}"
ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
NAME="lightpanda-${ARCH}-${OS}"
DEST="${ROOT}/dist/sdk/${NAME}"

rm -rf "${DEST}"
mkdir -p "${DEST}"

copied=0
for f in \
  "${ROOT}/zig-out/lib/liblightpanda.so" \
  "${ROOT}/zig-out/lib/liblightpanda.dylib" \
  "${ROOT}/zig-out/lib/lightpanda.lib" \
  "${ROOT}/zig-out/bin/lightpanda.dll"
do
  if [[ -f "${f}" ]]; then
    cp "${f}" "${DEST}/"
    copied=1
    dest="${DEST}/$(basename "${f}")"
    if command -v strip >/dev/null 2>&1; then
      case "${OS}" in
        macos) strip -x -S "${dest}" || true ;;
        windows) ;;
        *) strip --strip-unneeded "${dest}" || true ;;
      esac
    fi
  fi
done

if [[ "${copied}" -eq 0 ]]; then
  echo "package-lib: no shared library under zig-out/" >&2
  ls -la "${ROOT}/zig-out/lib" "${ROOT}/zig-out/bin" >&2 || true
  exit 1
fi

cp "${ROOT}/sdk/lightpanda/include/lightpanda.h" "${DEST}/"
printf '%s-%s\n' "${ARCH}" "${OS}" > "${DEST}/target.txt"
cat > "${DEST}/lightpanda.pc" <<EOF
prefix=/usr/local
libdir=\${prefix}/lib
includedir=\${prefix}/include
Name: lightpanda
Description: Lightpanda in-process engine
Version: 0.1.0
Libs: -L\${libdir} -llightpanda
Cflags: -I\${includedir}
EOF

rm -f "${ROOT}/dist/sdk/${NAME}.zip"
if command -v zip >/dev/null 2>&1; then
  (cd "${ROOT}/dist/sdk" && zip -r "${NAME}.zip" "${NAME}")
else
  python3 -c 'import pathlib,sys,zipfile; root=pathlib.Path(sys.argv[1]); name=sys.argv[2]; dest=root/(name+".zip"); src=root/name; zf=zipfile.ZipFile(dest,"w",zipfile.ZIP_DEFLATED); 
[zf.write(p, p.relative_to(root).as_posix()) for p in src.rglob("*") if p.is_file()]; zf.close()' \
    "${ROOT}/dist/sdk" "${NAME}"
fi
echo "wrote ${ROOT}/dist/sdk/${NAME}.zip"
