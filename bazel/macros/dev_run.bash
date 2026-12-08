#!/usr/bin/env bash

set -euo pipefail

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

PUSH_RLOCATION="${1}"
REGISTRY="${2}"
REPOSITORY="${3}"
TAG="${4}"
CONTAINER_NAME="${5}"
PORT="${6}"
REGISTRY_CONTAINER="${7}"

IMAGE_REF="${REGISTRY}/${REPOSITORY}:${TAG}"
REGISTRY_PORT="${REGISTRY##*:}"

if [[ "$(docker inspect -f '{{.State.Running}}' "${REGISTRY_CONTAINER}" 2>/dev/null || true)" != "true" ]]; then
    docker rm -f "${REGISTRY_CONTAINER}" >/dev/null 2>&1 || true
    docker run -d --restart unless-stopped \
        -e "REGISTRY_HTTP_ADDR=0.0.0.0:${REGISTRY_PORT}" \
        -p "${REGISTRY_PORT}:${REGISTRY_PORT}" \
        --name "${REGISTRY_CONTAINER}" registry:2 >/dev/null
    echo "Started local registry ${REGISTRY_CONTAINER} on ${REGISTRY}."
fi

PUSH_BIN="$(rlocation "${PUSH_RLOCATION}")"
if [[ -z "${PUSH_BIN}" || ! -x "${PUSH_BIN}" ]]; then
    echo "ERROR: push binary ${PUSH_RLOCATION} is not found." >&2
    exit 1
fi
"${PUSH_BIN}"

docker rm -f "${CONTAINER_NAME}" >/dev/null 2>&1 || true
docker run -d --pull always --name "${CONTAINER_NAME}" -p "${PORT}" "${IMAGE_REF}" >/dev/null
echo "Running ${CONTAINER_NAME} from ${IMAGE_REF} on ${PORT}."
