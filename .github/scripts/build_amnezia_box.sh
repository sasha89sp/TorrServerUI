#!/usr/bin/env bash
# Builds amnezia-box (sing-box fork with with_awg) from source for the target platform.
# Usage: bash .github/scripts/build_amnezia_box.sh <target> <output_path>
# Targets: windows-amd64 | linux-amd64 | darwin-arm64 | darwin-amd64 | darwin-universal | android-arm64
set -euo pipefail

TARGET="${1:-}"
OUT_PATH="${2:-}"
if [ -z "${TARGET}" ] || [ -z "${OUT_PATH}" ]; then
  echo "Usage: $0 <windows-amd64|linux-amd64|darwin-arm64|darwin-amd64|darwin-universal|android-arm64> <output_path>" >&2
  exit 1
fi

TAGS="with_gvisor,with_quic,with_dhcp,with_wireguard,with_utls,with_clash_api,with_tailscale,with_awg"
REPO_URL="https://github.com/amnezia-vpn/amnezia-box.git"
SRC_DIR="${RUNNER_TEMP:-/tmp}/amnezia-box-src"

mkdir -p "$(dirname "${OUT_PATH}")"
OUT_ABS="$(cd "$(dirname "${OUT_PATH}")" && pwd)/$(basename "${OUT_PATH}")"

if [ ! -d "${SRC_DIR}/.git" ]; then
  rm -rf "${SRC_DIR}"
  git clone --depth 1 "${REPO_URL}" "${SRC_DIR}"
else
  git -C "${SRC_DIR}" fetch --depth 1 origin main || true
  git -C "${SRC_DIR}" checkout -f FETCH_HEAD || true
fi

export GOTOOLCHAIN="${GOTOOLCHAIN:-local}"
cd "${SRC_DIR}"

case "${TARGET}" in
  windows-amd64)
    CGO_ENABLED=0 GOOS=windows GOARCH=amd64 \
      go build -v -trimpath -ldflags="-s -w -buildid=" -tags "${TAGS}" -o "${OUT_ABS}" ./cmd/sing-box
    ;;
  linux-amd64)
    CGO_ENABLED=0 GOOS=linux GOARCH=amd64 \
      go build -v -trimpath -ldflags="-s -w -buildid=" -tags "${TAGS}" -o "${OUT_ABS}" ./cmd/sing-box
    chmod +x "${OUT_ABS}"
    ;;
  darwin-arm64)
    CGO_ENABLED=0 GOOS=darwin GOARCH=arm64 \
      go build -v -trimpath -ldflags="-s -w -buildid=" -tags "${TAGS}" -o "${OUT_ABS}" ./cmd/sing-box
    chmod +x "${OUT_ABS}"
    ;;
  darwin-amd64)
    CGO_ENABLED=0 GOOS=darwin GOARCH=amd64 \
      go build -v -trimpath -ldflags="-s -w -buildid=" -tags "${TAGS}" -o "${OUT_ABS}" ./cmd/sing-box
    chmod +x "${OUT_ABS}"
    ;;
  darwin-universal)
    CGO_ENABLED=0 GOOS=darwin GOARCH=arm64 \
      go build -v -trimpath -ldflags="-s -w -buildid=" -tags "${TAGS}" -o "${OUT_ABS}.arm64" ./cmd/sing-box
    CGO_ENABLED=0 GOOS=darwin GOARCH=amd64 \
      go build -v -trimpath -ldflags="-s -w -buildid=" -tags "${TAGS}" -o "${OUT_ABS}.amd64" ./cmd/sing-box
    lipo -create -output "${OUT_ABS}" "${OUT_ABS}.arm64" "${OUT_ABS}.amd64"
    rm -f "${OUT_ABS}.arm64" "${OUT_ABS}.amd64"
    chmod +x "${OUT_ABS}"
    ;;
  android-arm64)
    NDK="${ANDROID_NDK_HOME:-${NDK_HOME:-}}"
    CC_BIN="${NDK}/toolchains/llvm/prebuilt/linux-x86_64/bin/aarch64-linux-android24-clang"
    if [ ! -x "${CC_BIN}" ]; then
      echo "::error::Android NDK clang not found at ${CC_BIN}" >&2
      exit 1
    fi
    CGO_ENABLED=1 GOOS=android GOARCH=arm64 CC="${CC_BIN}" \
      go build -v -trimpath -ldflags="-s -w -buildid=" -tags "${TAGS}" -o "${OUT_ABS}" ./cmd/sing-box
    chmod +x "${OUT_ABS}"
    ;;
  *)
    echo "Unknown target: ${TARGET}" >&2
    exit 1
    ;;
esac

ls -lh "${OUT_ABS}"
