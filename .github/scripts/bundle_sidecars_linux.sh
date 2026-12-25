#!/usr/bin/env bash
# Bundles all Linux x86_64 sidecars into src-tauri/sidecars/ for Tauri AppImage builds.
# Emits a clear [OK]/[MISSING] summary to stdout and GITHUB_STEP_SUMMARY.
set -uo pipefail

SDIR="${1:-src-tauri/sidecars}"
mkdir -p "${SDIR}"
TMP="$(mktemp -d)"
trap 'rm -rf "${TMP}"' EXIT

UA="User-Agent: AsrX-CI/1.0"

dl_file() {
  local url="$1"
  local dst="$2"
  local min_bytes="${3:-100000}"
  curl -fsSL --retry 3 --retry-delay 2 -H "${UA}" "${url}" -o "${dst}" || return 1
  local sz
  sz="$(stat -c%s "${dst}" 2>/dev/null || echo 0)"
  if [ "${sz}" -lt "${min_bytes}" ]; then
    rm -f "${dst}"
    return 1
  fi
  chmod +x "${dst}"
  return 0
}

# 1. amnezia-box (built strictly in prior step if missing)
if [ ! -f "${SDIR}/amnezia-box" ]; then
  bash .github/scripts/build_amnezia_box.sh linux-amd64 "${SDIR}/amnezia-box"
fi

# 2. TorrServer (MatriX)
if [ ! -f "${SDIR}/TorrServer-linux-amd64" ]; then
  dl_file "https://github.com/YouROK/TorrServer/releases/latest/download/TorrServer-linux-amd64" "${SDIR}/TorrServer-linux-amd64" 5000000 \
    || echo "::warning::TorrServer-linux-amd64 download failed"
fi

# 3. rqbit
if [ ! -f "${SDIR}/rqbit" ]; then
  RQ_URL="$(curl -fsSL -H "${UA}" 'https://api.github.com/repos/ikatson/rqbit/releases/latest' | python3 -c 'import sys,json; d=json.load(sys.stdin); print(next((a["browser_download_url"] for a in d.get("assets",[]) if "linux" in a["name"].lower() and ("x86_64" in a["name"].lower() or "amd64" in a["name"].lower())), ""))' 2>/dev/null || true)"
  if [ -n "${RQ_URL}" ]; then
    if dl_file "${RQ_URL}" "${TMP}/rqbit-dl" 1000000; then
      case "${RQ_URL}" in
        *.tar.gz|*.tgz) tar -xzf "${TMP}/rqbit-dl" -C "${TMP}" && find "${TMP}" -type f -name 'rqbit' -exec cp {} "${SDIR}/rqbit" \; && chmod +x "${SDIR}/rqbit" ;;
        *) cp "${TMP}/rqbit-dl" "${SDIR}/rqbit" && chmod +x "${SDIR}/rqbit" ;;
      esac
    fi
  else
    echo "::warning::No Linux amd64 rqbit release asset found"
  fi
fi

# 4. aria2c (static Linux x86_64)
if [ ! -f "${SDIR}/aria2c" ]; then
  A2_URL="$(curl -fsSL -H "${UA}" 'https://api.github.com/repos/q3aql/aria2-static-builds/releases/latest' | python3 -c 'import sys,json; d=json.load(sys.stdin); print(next((a["browser_download_url"] for a in d.get("assets",[]) if "linux" in a["name"].lower() and ("64bit" in a["name"].lower() or "x86_64" in a["name"].lower() or "amd64" in a["name"].lower()) and a["name"].endswith((".tar.bz2",".tar.gz",".zip"))), ""))' 2>/dev/null || true)"
  if [ -n "${A2_URL}" ] && dl_file "${A2_URL}" "${TMP}/aria2-dl" 500000; then
    mkdir -p "${TMP}/aria2-ext"
    case "${A2_URL}" in
      *.tar.bz2) tar -xjf "${TMP}/aria2-dl" -C "${TMP}/aria2-ext" ;;
      *.tar.gz|*.tgz) tar -xzf "${TMP}/aria2-dl" -C "${TMP}/aria2-ext" ;;
      *.zip) unzip -q "${TMP}/aria2-dl" -d "${TMP}/aria2-ext" ;;
    esac
    A2_BIN="$(find "${TMP}/aria2-ext" -type f -name 'aria2c' | head -n 1 || true)"
    [ -n "${A2_BIN}" ] && cp "${A2_BIN}" "${SDIR}/aria2c" && chmod +x "${SDIR}/aria2c"
  fi
fi

# 5. ffmpeg (static Linux x64)
if [ ! -f "${SDIR}/ffmpeg" ]; then
  dl_file "https://github.com/eugeneware/ffmpeg-static/releases/latest/download/ffmpeg-linux-x64" "${SDIR}/ffmpeg" 10000000 \
    || echo "::warning::ffmpeg-linux-x64 download failed"
fi

# 6. yt-dlp (Linux x64 standalone binary)
if [ ! -f "${SDIR}/yt-dlp" ]; then
  dl_file "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_linux" "${SDIR}/yt-dlp" 2000000 \
    || dl_file "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp" "${SDIR}/yt-dlp" 1000000 \
    || echo "::warning::yt-dlp download failed"
fi

# 7. gallery-dl (Linux x86_64 binary or zipapp fallback)
if [ ! -f "${SDIR}/gallery-dl" ]; then
  dl_file "https://github.com/mikf/gallery-dl/releases/latest/download/gallery-dl.bin" "${SDIR}/gallery-dl" 1000000 \
    || dl_file "https://github.com/mikf/gallery-dl/releases/latest/download/gallery-dl" "${SDIR}/gallery-dl" 200000 \
    || echo "::warning::gallery-dl download failed"
fi

# 8. Tor + lyrebird (Tor Expert Bundle Linux x86_64)
if [ ! -f "${SDIR}/tor" ] || [ ! -f "${SDIR}/lyrebird" ]; then
  TOR_VER="$(curl -fsSL -H "${UA}" 'https://dist.torproject.org/torbrowser/' | grep -oE 'href="[0-9]+\.[0-9]+(\.[0-9]+)?/"' | sed 's/href="//;s/\/"//' | sort -Vu | tail -n 1 || true)"
  if [ -n "${TOR_VER}" ]; then
    TOR_URL="https://dist.torproject.org/torbrowser/${TOR_VER}/tor-expert-bundle-linux-x86_64-${TOR_VER}.tar.gz"
    if dl_file "${TOR_URL}" "${TMP}/tor.tar.gz" 3000000; then
      mkdir -p "${TMP}/tor-ext"
      tar -xzf "${TMP}/tor.tar.gz" -C "${TMP}/tor-ext"
      TOR_BIN="$(find "${TMP}/tor-ext" -type f -name 'tor' | head -n 1 || true)"
      LYRE_BIN="$(find "${TMP}/tor-ext" -type f -name 'lyrebird' | head -n 1 || true)"
      [ -n "${TOR_BIN}" ] && cp "${TOR_BIN}" "${SDIR}/tor" && chmod +x "${SDIR}/tor"
      [ -n "${LYRE_BIN}" ] && cp "${LYRE_BIN}" "${SDIR}/lyrebird" && chmod +x "${SDIR}/lyrebird"
    else
      echo "::warning::Tor Expert Bundle Linux download failed (${TOR_VER})"
    fi
  fi
fi

# 9. asrx-p2p (isolated P2P daemon from rolling release)
if [ ! -f "${SDIR}/asrx-p2p" ]; then
  dl_file "https://github.com/sasha89sp/TorrServerUI/releases/download/asrx-p2p-latest/asrx-p2p-linux-x64" "${SDIR}/asrx-p2p" 500000 \
    || echo "::warning::asrx-p2p-linux-x64 not available in release asrx-p2p-latest"
fi

# 10. mpv is not copied from host (unportable without shared libraries); rely on system mpv or AppImage package
if [ ! -f "${SDIR}/mpv" ]; then
  echo "::notice::Linux AppImage uses system mpv (host /usr/bin/mpv is not portable without its shared libraries)"
fi

# Summary report + fail if amnezia-box is missing
MISSING=0
{
  echo "### Sidecars Summary — Linux x86_64"
  echo "| Binary | Status | Size |"
  echo "| --- | :---: | ---: |"
  for name in amnezia-box TorrServer-linux-amd64 rqbit aria2c ffmpeg yt-dlp gallery-dl tor lyrebird asrx-p2p mpv; do
    if [ -f "${SDIR}/${name}" ]; then
      echo "| \`${name}\` | OK | $(du -h "${SDIR}/${name}" | cut -f1) |"
      echo "[OK] ${name}" >&2
    else
      echo "| \`${name}\` | MISSING | — |"
      echo "[MISSING] ${name}" >&2
      MISSING=$((MISSING + 1))
    fi
  done
} >> "${GITHUB_STEP_SUMMARY:-/dev/null}"

for req in amnezia-box TorrServer-linux-amd64 gallery-dl yt-dlp; do
  [ -f "${SDIR}/${req}" ] || { echo "::error::Missing required Linux sidecar: ${req}"; exit 1; }
done
echo "Linux sidecars bundled (missing optional: ${MISSING})"
