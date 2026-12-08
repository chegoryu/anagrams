#!/usr/bin/env bash

set -euo pipefail

DST="${BAZEL_OUTPUT_PATH:-}"
if [[ -z "${DST}" ]]; then
    echo "WARNING: BAZEL_OUTPUT_PATH is not set, skipping file writing." >&2
    exit 0
fi
mkdir -p "$(dirname -- "${DST}")"

# --- begin runfiles.bash initialization v3 ---
# Copy-pasted from the Bazel Bash runfiles library v3.
set -uo pipefail
set +e
f=bazel_tools/tools/bash/runfiles/runfiles.bash
# shellcheck disable=SC1090
source "${RUNFILES_DIR:-/dev/null}/$f" 2>/dev/null ||
    source "$(grep -sm1 "^$f " "${RUNFILES_MANIFEST_FILE:-/dev/null}" | cut -f2- -d' ')" 2>/dev/null ||
    source "$0.runfiles/$f" 2>/dev/null ||
    source "$(grep -sm1 "^$f " "$0.runfiles_manifest" | cut -f2- -d' ')" 2>/dev/null ||
    source "$(grep -sm1 "^$f " "$0.exe.runfiles_manifest" | cut -f2- -d' ')" 2>/dev/null ||
    {
        echo >&2 "ERROR: cannot find $f"
        exit 1
    }
f=
set -e
# --- end runfiles.bash initialization v3 ---

SRC=$(rlocation "${1}")
if [[ -z "${SRC}" || ! -f "${SRC}" ]]; then
    echo "ERROR: ${SRC} is not found" >&2
    exit 1
fi

cp -H --no-preserve=mode,ownership,timestamps "${SRC}" "${DST}"

echo "Copied ${SRC} to ${DST}"
