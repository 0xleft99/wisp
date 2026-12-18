#!/bin/sh
# RUSTC_WORKSPACE_WRAPPER: leave host proc macros and third-party Servo untouched.
set -eu
rustc=$1
shift
case "$*" in
  *"--crate-name wisp "*|*"--crate-name wisp_servo "*|*"--crate-name wisp_runtime "*|*"--crate-name wisp_core "*|*"--crate-name wisp_navigation "*|*"--crate-name perf "*)
    case "$WISP_PGO_PHASE" in
      train) set -- "$@" "-Cprofile-generate=$WISP_PGO_DIR/raw" ;;
      use) set -- "$@" "-Cprofile-use=$WISP_PGO_DIR/wisp.profdata" ;;
      *) exit 2 ;;
    esac ;;
esac
exec "$rustc" "$@"
