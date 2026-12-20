#!/usr/bin/env bash
# Best-effort Android arm64 W^X sidecar bundler into jniLibs/arm64-v8a/lib*.so.
# Validates AArch64 ELF header and minimum size before placing each binary into the APK.
set +e

JNI_DIR="${1:-android/app/src/main/jniLibs/arm64-v8a}"
LLVM_BIN="${ANDROID_NDK_HOME}/toolchains/llvm/prebuilt/linux-x86_64/bin"
READELF="${LLVM_BIN}/llvm-readelf"
TMP="$(mktemp -d)"
mkdir -p "${JNI_DIR}"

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

# 1. Official Tor Expert Bundle for Android aarch64 (libtor.so + liblyrebird.so)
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
  else
    echo "::warning::Could not download Tor Expert Bundle for Android (${TOR_VER})"
  fi
fi

# 2. Optional rqbit (if upstream publishes an android/aarch64 binary)
RQ_URL="$(curl -fsSL -H 'User-Agent: AsrX-CI/1.0' 'https://api.github.com/repos/ikatson/rqbit/releases/latest' | python3 -c 'import sys,json; d=json.load(sys.stdin); print(next((a["browser_download_url"] for a in d.get("assets",[]) if "android" in a["name"].lower() and ("aarch64" in a["name"].lower() or "arm64" in a["name"].lower())), ""))' 2>/dev/null)"
if [ -n "${RQ_URL}" ]; then
  if curl -fsSL --retry 2 -H 'User-Agent: AsrX-CI/1.0' "${RQ_URL}" -o "${TMP}/rqbit-dl"; then
    verify_and_install "${TMP}/rqbit-dl" "librqbit_bin.so" 1000000
  fi
else
  echo "::notice::No prebuilt Android arm64 asset in ikatson/rqbit; Android uses bundled MatriX and optional aria2c"
fi

# 3. Optional wireproxy / awg-proxy (if upstream publishes an android arm64 binary)
for repo in bropines/awg-wireproxy windtf/wireproxy; do
  WP_URL="$(curl -fsSL -H 'User-Agent: AsrX-CI/1.0' "https://api.github.com/repos/${repo}/releases/latest" | python3 -c 'import sys,json; d=json.load(sys.stdin); print(next((a["browser_download_url"] for a in d.get("assets",[]) if "android" in a["name"].lower() and ("arm64" in a["name"].lower() or "aarch64" in a["name"].lower())), ""))' 2>/dev/null)"
  if [ -n "${WP_URL}" ]; then
    if curl -fsSL --retry 2 -H 'User-Agent: AsrX-CI/1.0' "${WP_URL}" -o "${TMP}/wp-dl"; then
      mkdir -p "${TMP}/wp-ext"
      case "${WP_URL}" in
        *.tar.gz|*.tgz) tar -xzf "${TMP}/wp-dl" -C "${TMP}/wp-ext" >/dev/null 2>&1 ;;
        *.zip) unzip -q "${TMP}/wp-dl" -d "${TMP}/wp-ext" >/dev/null 2>&1 ;;
        *) cp "${TMP}/wp-dl" "${TMP}/wp-ext/wireproxy" ;;
      esac
      WP_BIN="$(find "${TMP}/wp-ext" -type f -name '*wireproxy*' | head -n 1)"
      if [ -n "${WP_BIN}" ] && verify_and_install "${WP_BIN}" "libwireproxy.so" 500000; then
        break
      fi
    fi
  fi
done

# 4. Optional static aria2c (arm64/aarch64 Linux static binary)
ARIA_URL="$(curl -fsSL -H 'User-Agent: AsrX-CI/1.0' 'https://api.github.com/repos/q3aql/aria2-static-builds/releases/latest' | python3 -c 'import sys,json; d=json.load(sys.stdin); print(next((a["browser_download_url"] for a in d.get("assets",[]) if ("aarch64" in a["name"].lower() or "arm64" in a["name"].lower()) and ("android" in a["name"].lower() or "linux" in a["name"].lower())), ""))' 2>/dev/null)"
if [ -n "${ARIA_URL}" ]; then
  if curl -fsSL --retry 2 -H 'User-Agent: AsrX-CI/1.0' "${ARIA_URL}" -o "${TMP}/aria-dl"; then
    mkdir -p "${TMP}/aria-ext"
    case "${ARIA_URL}" in
      *.tar.gz|*.tgz) tar -xzf "${TMP}/aria-dl" -C "${TMP}/aria-ext" >/dev/null 2>&1 ;;
      *.tar.bz2) tar -xjf "${TMP}/aria-dl" -C "${TMP}/aria-ext" >/dev/null 2>&1 ;;
      *.zip) unzip -q "${TMP}/aria-dl" -d "${TMP}/aria-ext" >/dev/null 2>&1 ;;
    esac
    ARIA_BIN="$(find "${TMP}/aria-ext" -type f -name 'aria2c' | head -n 1)"
    [ -n "${ARIA_BIN}" ] && verify_and_install "${ARIA_BIN}" "libaria2c.so" 500000
  fi
fi

# 5. Standalone asrx-p2p sidecar (Android arm64-v8a W^X binary from rolling release)
P2P_URL="https://github.com/sasha89sp/TorrServerUI/releases/download/asrx-p2p-latest/libasrx_p2p.so"
if curl -fsSL --retry 2 -H 'User-Agent: AsrX-CI/1.0' "${P2P_URL}" -o "${TMP}/libasrx_p2p.so"; then
  verify_and_install "${TMP}/libasrx_p2p.so" "libasrx_p2p.so" 500000
else
  echo "::warning::Prebuilt libasrx_p2p.so not yet available in release asrx-p2p-latest (run build-asrx-p2p.yml once)"
fi

rm -rf "${TMP}"
echo "Android jniLibs/arm64-v8a contents:"
ls -lh "${JNI_DIR}"
exit 0
