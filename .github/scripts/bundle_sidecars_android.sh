#!/usr/bin/env bash
# Android arm64 sidecar & embedded runtime bundler for AsrX.
# Bundles native W^X AArch64 ELF sidecars (lib*.so), Tor geoip/geoip6 assets,
# pure-Python gallerydl.zip asset, and hev-socks5-tunnel.aar for Android VpnService TUN.
set +e

JNI_DIR="${1:-src-tauri/gen/android/app/src/main/jniLibs/arm64-v8a}"
APP_MAIN_DIR="$(cd "$(dirname "$(dirname "${JNI_DIR}")")" && pwd)"
ASSETS_DIR="${2:-${APP_MAIN_DIR}/assets}"
LIBS_DIR="${3:-$(cd "$(dirname "${APP_MAIN_DIR}")/.." && pwd)/libs}"
LLVM_BIN="${ANDROID_NDK_HOME}/toolchains/llvm/prebuilt/linux-x86_64/bin"
READELF="${LLVM_BIN}/llvm-readelf"
TMP="$(mktemp -d)"

mkdir -p "${JNI_DIR}" "${ASSETS_DIR}/data" "${LIBS_DIR}"

verify_and_install() {
  local src="$1"
  local dst_name="$2"
  local min_bytes="${3:-100000}"
  [ -f "${src}" ] || return 1
  local sz
  sz="$(stat -c%s "${src}" 2>/dev/null || echo 0)"
  if [ "${sz}" -lt "${min_bytes}" ]; then
    echo "::warning::Skipping ${dst_name} (too small: ${sz} bytes)"
    return 1
  fi
  if [ -x "${READELF}" ] && ! "${READELF}" -h "${src}" 2>/dev/null | grep -q "AArch64"; then
    echo "::warning::Skipping ${dst_name} (not an AArch64 ELF binary)"
    return 1
  fi
  cp "${src}" "${JNI_DIR}/${dst_name}"
  chmod +x "${JNI_DIR}/${dst_name}"
  echo "Bundled Android W^X sidecar ${dst_name} (${sz} bytes)"
  return 0
}

# 1. Official Tor Expert Bundle for Android aarch64 (libtor.so + liblyrebird.so + geoip/geoip6)
TOR_VER="$(curl -fsSL -H 'User-Agent: AsrX-CI/1.0' 'https://dist.torproject.org/torbrowser/' | grep -oE 'href="[0-9]+\.[0-9]+(\.[0-9]+)?/"' | sed 's/href="//;s/\/"//' | sort -Vu | tail -n 1)"
if [ -n "${TOR_VER}" ]; then
  TOR_URL="https://dist.torproject.org/torbrowser/${TOR_VER}/tor-expert-bundle-android-aarch64-${TOR_VER}.tar.gz"
  if curl -fsSL --retry 2 --retry-delay 2 -H 'User-Agent: AsrX-CI/1.0' "${TOR_URL}" -o "${TMP}/tor-android.tar.gz"; then
    mkdir -p "${TMP}/tor-ext"
    tar -xzf "${TMP}/tor-android.tar.gz" -C "${TMP}/tor-ext" >/dev/null 2>&1
    TOR_BIN="$(find "${TMP}/tor-ext" -type f \( -name 'libtor.so' -o -name 'tor' \) | head -n 1)"
    [ -n "${TOR_BIN}" ] && verify_and_install "${TOR_BIN}" "libtor.so" 500000
    LYRE_BIN="$(find "${TMP}/tor-ext" -type f \( -name 'liblyrebird.so' -o -name 'lyrebird' \) | head -n 1)"
    [ -n "${LYRE_BIN}" ] && verify_and_install "${LYRE_BIN}" "liblyrebird.so" 500000
    GEOIP_FILE="$(find "${TMP}/tor-ext" -type f -name 'geoip' | head -n 1)"
    [ -n "${GEOIP_FILE}" ] && cp "${GEOIP_FILE}" "${ASSETS_DIR}/data/geoip"
    GEOIP6_FILE="$(find "${TMP}/tor-ext" -type f -name 'geoip6' | head -n 1)"
    [ -n "${GEOIP6_FILE}" ] && cp "${GEOIP6_FILE}" "${ASSETS_DIR}/data/geoip6"
  else
    echo "::warning::Could not download Tor Expert Bundle for Android (${TOR_VER})"
  fi
fi

# Fallback download for Tor geoip / geoip6 if missing from tar
for gname in geoip geoip6; do
  if [ ! -f "${ASSETS_DIR}/data/${gname}" ]; then
    curl -fsSL --retry 2 -H 'User-Agent: AsrX-CI/1.0' \
      "https://gitlab.torproject.org/tpo/core/tor/-/raw/main/src/config/${gname}" \
      -o "${ASSETS_DIR}/data/${gname}" || true
  fi
  if [ -f "${ASSETS_DIR}/data/${gname}" ]; then
    echo "Bundled Tor ${gname} ($(stat -c%s "${ASSETS_DIR}/data/${gname}") bytes)"
  else
    echo "::warning::Missing Tor ${gname} asset"
  fi
done

# 2. rqbit (prefer prebuilt/cross-compiled RQBIT_ANDROID_BIN, fallback to upstream release)
if [ -n "${RQBIT_ANDROID_BIN:-}" ] && [ -f "${RQBIT_ANDROID_BIN}" ]; then
  verify_and_install "${RQBIT_ANDROID_BIN}" "librqbit_bin.so" 1000000
else
  RQ_URL="$(curl -fsSL -H 'User-Agent: AsrX-CI/1.0' 'https://api.github.com/repos/ikatson/rqbit/releases/latest' | python3 -c 'import sys,json; d=json.load(sys.stdin); print(next((a["browser_download_url"] for a in d.get("assets",[]) if "android" in a["name"].lower() and ("aarch64" in a["name"].lower() or "arm64" in a["name"].lower())), ""))' 2>/dev/null)"
  if [ -n "${RQ_URL}" ]; then
    if curl -fsSL --retry 2 -H 'User-Agent: AsrX-CI/1.0' "${RQ_URL}" -o "${TMP}/rqbit-dl"; then
      verify_and_install "${TMP}/rqbit-dl" "librqbit_bin.so" 1000000
    fi
  else
    echo "::notice::No RQBIT_ANDROID_BIN or upstream arm64 release; Android uses MatriX"
  fi
fi

# 3. amnezia-box (libamneziabox.so built from amnezia-vpn/amnezia-box via Go + NDK)
AMZ_CACHED="${AMNEZIA_BOX_ANDROID_BIN:-/tmp/libamneziabox.so}"
if [ -f "${AMZ_CACHED}" ]; then
  verify_and_install "${AMZ_CACHED}" "libamneziabox.so" 1000000
elif command -v go >/dev/null 2>&1 && [ -n "${ANDROID_NDK_HOME:-}" ]; then
  if bash .github/scripts/build_amnezia_box.sh android-arm64 "${TMP}/libamneziabox.so"; then
    verify_and_install "${TMP}/libamneziabox.so" "libamneziabox.so" 1000000
  else
    echo "::warning::amnezia-box android-arm64 build failed"
  fi
else
  echo "::warning::Skipping libamneziabox.so (Go toolchain or NDK unavailable)"
fi

# 4. Standalone asrx-p2p sidecar (Android arm64-v8a W^X binary from rolling release)
P2P_URL="https://github.com/sasha89sp/TorrServerUI/releases/download/asrx-p2p-latest/libasrx_p2p.so"
if curl -fsSL --retry 2 -H 'User-Agent: AsrX-CI/1.0' "${P2P_URL}" -o "${TMP}/libasrx_p2p.so"; then
  verify_and_install "${TMP}/libasrx_p2p.so" "libasrx_p2p.so" 500000
else
  echo "::warning::Prebuilt libasrx_p2p.so not yet available in release asrx-p2p-latest"
fi

# 5. hev-socks5-tunnel AAR (Android VpnService TUN <-> amnezia-box SOCKS5)
HEV_AAR_DST="${LIBS_DIR}/hev-socks5-tunnel.aar"
if [ -n "${HEV_AAR_CACHE:-}" ] && [ -f "${HEV_AAR_CACHE}" ] && [ "$(stat -c%s "${HEV_AAR_CACHE}" 2>/dev/null || echo 0)" -gt 50000 ]; then
  cp "${HEV_AAR_CACHE}" "${HEV_AAR_DST}"
  echo "Using cached hev-socks5-tunnel.aar"
else
  HEV_URL="$(curl -fsSL -H 'User-Agent: AsrX-CI/1.0' 'https://api.github.com/repos/heiher/hev-socks5-tunnel/releases/latest' | python3 -c 'import sys,json; d=json.load(sys.stdin); print(next((a["browser_download_url"] for a in d.get("assets",[]) if a["name"].lower().endswith(".aar")), ""))' 2>/dev/null)"
  if [ -n "${HEV_URL}" ]; then
    if curl -fsSL --retry 2 -H 'User-Agent: AsrX-CI/1.0' "${HEV_URL}" -o "${TMP}/hev.aar"; then
      if unzip -tq "${TMP}/hev.aar" >/dev/null 2>&1; then
        cp "${TMP}/hev.aar" "${HEV_AAR_DST}"
        [ -n "${HEV_AAR_CACHE:-}" ] && mkdir -p "$(dirname "${HEV_AAR_CACHE}")" && cp "${TMP}/hev.aar" "${HEV_AAR_CACHE}"
        echo "Bundled hev-socks5-tunnel.aar ($(stat -c%s "${HEV_AAR_DST}") bytes)"
      else
        echo "::warning::Downloaded hev-socks5-tunnel.aar failed zip check"
      fi
    fi
  else
    echo "::warning::Could not locate hev-socks5-tunnel AAR release asset"
  fi
fi

# 6. Pure-Python gallery-dl bundle (assets/gallerydl.zip) executed via youtubedl-android's libpython.so
GD_ZIP_DST="${ASSETS_DIR}/gallerydl.zip"
if [ -n "${GALLERYDL_ZIP_CACHE:-}" ] && [ -f "${GALLERYDL_ZIP_CACHE}" ] && [ "$(stat -c%s "${GALLERYDL_ZIP_CACHE}" 2>/dev/null || echo 0)" -gt 100000 ]; then
  cp "${GALLERYDL_ZIP_CACHE}" "${GD_ZIP_DST}"
  echo "Using cached gallerydl.zip"
elif command -v python3 >/dev/null 2>&1; then
  GD_STAGE="${TMP}/gd_stage"
  mkdir -p "${GD_STAGE}"
  if python3 -m pip install --quiet --no-compile --target "${GD_STAGE}" gallery-dl requests urllib3 idna charset_normalizer certifi; then
    # Strip host-compiled C extensions (.so/.pyd) & caches so packages run purely in Android libpython.so
    find "${GD_STAGE}" \( -name '*.so' -o -name '*.pyd' -o -name '__pycache__' -o -name '*.dist-info' -o -name 'bin' \) -exec rm -rf {} + 2>/dev/null || true
    if [ -f "${GD_STAGE}/gallery_dl/__main__.py" ]; then
      (cd "${GD_STAGE}" && zip -qr "${GD_ZIP_DST}" .)
      [ -n "${GALLERYDL_ZIP_CACHE:-}" ] && mkdir -p "$(dirname "${GALLERYDL_ZIP_CACHE}")" && cp "${GD_ZIP_DST}" "${GALLERYDL_ZIP_CACHE}"
      echo "Bundled pure-Python gallerydl.zip ($(stat -c%s "${GD_ZIP_DST}") bytes)"
    else
      echo "::warning::gallery_dl/__main__.py missing after pip install"
    fi
  else
    echo "::warning::pip install gallery-dl failed; skipping gallerydl.zip"
  fi
fi

rm -rf "${TMP}"
echo "Android jniLibs/arm64-v8a contents:"
ls -lh "${JNI_DIR}"
exit 0
