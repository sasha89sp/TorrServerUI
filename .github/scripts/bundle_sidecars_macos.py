#!/usr/bin/env python3
"""Bundle ready-made sidecar binaries into a macOS AsrX.app bundle.

All downloads are best-effort with size checks so upstream asset renames warn instead of breaking releases.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import stat
import subprocess
import sys
import tarfile
import tempfile
import urllib.request
import zipfile
from pathlib import Path

UA = {"User-Agent": "AsrX-CI/1.0"}


def fetch_json(url: str) -> dict:
    req = urllib.request.Request(url, headers=UA)
    with urllib.request.urlopen(req, timeout=30) as resp:
        return json.loads(resp.read().decode("utf-8"))


def download_file(url: str, dest: Path, min_bytes: int = 50_000) -> bool:
    try:
        req = urllib.request.Request(url, headers=UA)
        with urllib.request.urlopen(req, timeout=120) as resp, dest.open("wb") as f:
            shutil.copyfileobj(resp, f)
        size = dest.stat().st_size
        if size < min_bytes:
            dest.unlink(missing_ok=True)
            print(f"::warning::Skipping {dest.name} (too small: {size} bytes)")
            return False
        print(f"Downloaded {dest.name} ({size} bytes)")
        return True
    except Exception as exc:
        print(f"::warning::Failed downloading {url}: {exc}")
        return False


def make_executable(path: Path) -> None:
    mode = path.stat().st_mode
    path.chmod(mode | stat.S_IXUSR | stat.S_IXGRP | stat.S_IXOTH)
    if sys.platform == "darwin" and path.is_file():
        try:
            with path.open("rb") as f:
                magic = f.read(4)
            # Ad-hoc sign Mach-O binaries only (skip Python zipapps / shell scripts)
            if magic in (
                b"\xcf\xfa\xed\xfe",
                b"\xfe\xed\xfa\xcf",
                b"\xca\xfe\xba\xbe",
                b"\xbe\xba\xfe\xca",
            ):
                subprocess.run(
                    ["codesign", "--force", "--sign", "-", str(path)],
                    check=False,
                    stdout=subprocess.DEVNULL,
                    stderr=subprocess.DEVNULL,
                )
        except Exception:
            pass


def extract_binary(archive: Path, out_dir: Path, names: list[str]) -> Path | None:
    ext_dir = archive.parent / f"ext_{archive.stem}"
    ext_dir.mkdir(parents=True, exist_ok=True)
    lname = archive.name.lower()
    if lname.endswith((".tar.gz", ".tgz", ".tar.xz")):
        with tarfile.open(archive, "r:*") as tf:
            tf.extractall(ext_dir)
    elif lname.endswith(".zip"):
        with zipfile.ZipFile(archive) as zf:
            zf.extractall(ext_dir)
    else:
        return archive

    for root, _, files in os.walk(ext_dir):
        for fname in files:
            low = fname.lower()
            if any(low == n.lower() or n.lower() in low for n in names):
                cand = Path(root) / fname
                if cand.is_file() and cand.stat().st_size > 50_000:
                    return cand
    return None


def bundle_from_github(
    repo: str,
    patterns: list[str],
    bin_names: list[str],
    dest: Path,
    tmp: Path,
    min_bytes: int = 100_000,
) -> bool:
    try:
        rel = fetch_json(f"https://api.github.com/repos/{repo}/releases/latest")
        assets = rel.get("assets", [])
        chosen = None
        for pat in patterns:
            rx = re.compile(pat, re.IGNORECASE)
            chosen = next((a for a in assets if rx.search(a.get("name", ""))), None)
            if chosen:
                break
        if not chosen:
            print(f"::warning::No matching asset in {repo} for {dest.name}")
            return False
        dl = tmp / chosen["name"]
        if not download_file(chosen["browser_download_url"], dl, min_bytes):
            return False
        found = extract_binary(dl, tmp, bin_names)
        if not found:
            print(f"::warning::{bin_names} not found inside {chosen['name']}")
            return False
        shutil.copy2(found, dest)
        make_executable(dest)
        print(f"Bundled {dest.name} ({dest.stat().st_size} bytes) into {dest.parent}")
        return True
    except Exception as exc:
        print(f"::warning::Skipping {dest.name} from {repo}: {exc}")
        return False


def bundle_tor(arch: str, macos_dir: Path, res_dir: Path, tmp: Path) -> None:
    slug = "macos-aarch64" if arch == "arm64" else "macos-x86_64"
    try:
        req = urllib.request.Request("https://dist.torproject.org/torbrowser/", headers=UA)
        with urllib.request.urlopen(req, timeout=30) as resp:
            html = resp.read().decode("utf-8", errors="ignore")
        vers = sorted(
            set(re.findall(r'href="(\d+\.\d+(?:\.\d+)?)/"', html)),
            key=lambda s: tuple(int(x) for x in s.split(".")),
            reverse=True,
        )
        if not vers:
            print("::warning::Could not determine latest Tor Expert Bundle version")
            return
        ver = vers[0]
        url = f"https://dist.torproject.org/torbrowser/{ver}/tor-expert-bundle-{slug}-{ver}.tar.gz"
        tar_path = tmp / f"tor-{arch}.tar.gz"
        if not download_file(url, tar_path, 3_000_000):
            return
        ext_dir = tmp / f"tor_ext_{arch}"
        ext_dir.mkdir(parents=True, exist_ok=True)
        with tarfile.open(tar_path, "r:gz") as tf:
            tf.extractall(ext_dir)
        for target_name in ("tor", "lyrebird"):
            for root, _, files in os.walk(ext_dir):
                if target_name in files:
                    src = Path(root) / target_name
                    dst = macos_dir / target_name
                    shutil.copy2(src, dst)
                    make_executable(dst)
                    print(f"Bundled {target_name} ({dst.stat().st_size} bytes) from Tor {ver}")
                    break
        # Bundle adjacent dynamic libraries required by Tor on macOS (e.g. libevent-2.1.7.dylib)
        for root, _, files in os.walk(ext_dir):
            for fname in sorted(files):
                if fname.endswith(".dylib") or ".dylib." in fname:
                    src = Path(root) / fname
                    dst = macos_dir / fname
                    shutil.copy2(src, dst)
                    make_executable(dst)
                    print(f"Bundled Tor dylib {fname} ({dst.stat().st_size} bytes)")
        data_dir = res_dir / "data"
        for geo in ("geoip", "geoip6"):
            for root, _, files in os.walk(ext_dir):
                if geo in files:
                    data_dir.mkdir(parents=True, exist_ok=True)
                    shutil.copy2(Path(root) / geo, data_dir / geo)
                    break
    except Exception as exc:
        print(f"::warning::Skipping Tor Expert Bundle ({arch}): {exc}")


def bundle_arch(arch: str, app: Path) -> None:
    macos_dir = app / "Contents" / "MacOS"
    res_dir = app / "Contents" / "Resources"
    macos_dir.mkdir(parents=True, exist_ok=True)
    res_dir.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix=f"asrx-macos-{arch}-") as td:
        tmp = Path(td)
        # 1. MatriX (TorrServer)
        matrix_name = "TorrServer-darwin-arm64" if arch == "arm64" else "TorrServer-darwin-amd64"
        matrix_dst = macos_dir / matrix_name
        if download_file(
            f"https://github.com/YouROK/TorrServer/releases/latest/download/{matrix_name}",
            matrix_dst,
            5_000_000,
        ):
            make_executable(matrix_dst)

        # 2. rqbit (upstream publishes universal macOS binary `rqbit-osx-universal`)
        rqbit_dst = macos_dir / "rqbit"
        if download_file(
            "https://github.com/ikatson/rqbit/releases/latest/download/rqbit-osx-universal",
            rqbit_dst,
            1_000_000,
        ):
            make_executable(rqbit_dst)
        else:
            arch_pats = (
                [r"osx.*universal", r"aarch64.*apple-darwin", r"darwin.*arm64", r"macos.*arm64"]
                if arch == "arm64"
                else [r"osx.*universal", r"x86_64.*apple-darwin", r"darwin.*amd64", r"macos.*x86_64"]
            )
            bundle_from_github("ikatson/rqbit", arch_pats, ["rqbit"], rqbit_dst, tmp, 1_000_000)

        # 3. Tor + lyrebird (amnezia-box replaces legacy wireproxy)
        bundle_tor(arch, macos_dir, res_dir, tmp)

        # 5. yt-dlp (universal macOS binary)
        yt_dst = macos_dir / "yt-dlp"
        if download_file(
            "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_macos",
            yt_dst,
            2_000_000,
        ):
            make_executable(yt_dst)

        # 6. Standalone asrx-p2p sidecar (universal macOS binary from rolling release)
        p2p_dst = macos_dir / "asrx-p2p"
        if download_file(
            "https://github.com/sasha89sp/TorrServerUI/releases/download/asrx-p2p-latest/asrx-p2p-macos-universal",
            p2p_dst,
            500_000,
        ):
            make_executable(p2p_dst)
        else:
            print("::warning::Prebuilt asrx-p2p-macos-universal not yet available in asrx-p2p-latest")

        # 7. ffmpeg (static binary for Smart TV audio transcoding, preview frames, and yt-dlp)
        ff_asset = "ffmpeg-darwin-arm64" if arch == "arm64" else "ffmpeg-darwin-x64"
        ff_dst = macos_dir / "ffmpeg"
        if download_file(
            f"https://github.com/eugeneware/ffmpeg-static/releases/latest/download/{ff_asset}",
            ff_dst,
            10_000_000,
        ):
            make_executable(ff_dst)

        if not ff_dst.is_file():
            brew_ff = shutil.which("ffmpeg")
            if brew_ff and Path(brew_ff).is_file():
                shutil.copy2(os.path.realpath(brew_ff), ff_dst)
                make_executable(ff_dst)

        # 8. gallery-dl (standalone Mach-O binary via PyInstaller, fallback to zipapp)
        gdl_dst = macos_dir / "gallery-dl"
        gdl_ok = False
        try:
            gdl_venv = tmp / f"gdl_venv_{arch}"
            subprocess.check_call(["python3", "-m", "venv", str(gdl_venv)])
            vpy = gdl_venv / "bin" / "python"
            subprocess.check_call([str(vpy), "-m", "pip", "install", "--quiet", "gallery-dl", "pyinstaller"])
            entry_py = tmp / "gdl_entry.py"
            entry_py.write_text("import sys, gallery_dl\nsys.exit(gallery_dl.main())\n", encoding="utf-8")
            dist_dir = tmp / f"gdl_dist_{arch}"
            work_dir = tmp / f"gdl_work_{arch}"
            subprocess.check_call([
                str(vpy), "-m", "PyInstaller",
                "--onefile", "--clean", "--noconfirm",
                "--name", "gallery-dl",
                "--distpath", str(dist_dir),
                "--workpath", str(work_dir),
                "--specpath", str(work_dir),
                str(entry_py),
            ])
            built = dist_dir / "gallery-dl"
            if built.is_file() and built.stat().st_size > 1_000_000:
                shutil.copy2(built, gdl_dst)
                make_executable(gdl_dst)
                print(f"Bundled standalone gallery-dl ({gdl_dst.stat().st_size} bytes)")
                gdl_ok = True
        except Exception as exc:
            print(f"::warning::Standalone PyInstaller gallery-dl failed ({arch}): {exc}")

        if not gdl_ok:
            try:
                gdl_pkg = tmp / f"gdl_pkg_{arch}"
                gdl_pkg.mkdir(parents=True, exist_ok=True)
                subprocess.check_call(
                    ["python3", "-m", "pip", "install", "--quiet", "--no-compile", "--target", str(gdl_pkg), "gallery-dl"]
                )
                import zipapp

                zipapp.create_archive(
                    gdl_pkg,
                    target=gdl_dst,
                    interpreter="/usr/bin/env python3",
                    main="gallery_dl:main",
                    compressed=True,
                )
                make_executable(gdl_dst)
                print(f"Bundled gallery-dl zipapp fallback ({gdl_dst.stat().st_size} bytes)")
            except Exception as exc:
                print(f"::warning::Skipping gallery-dl bundling ({arch}): {exc}")


def merge_universal(arm_app: Path, x64_app: Path, uni_app: Path) -> None:
    arm_m = arm_app / "Contents" / "MacOS"
    x64_m = x64_app / "Contents" / "MacOS"
    uni_m = uni_app / "Contents" / "MacOS"
    uni_m.mkdir(parents=True, exist_ok=True)
    for name in ("rqbit", "tor", "lyrebird", "yt-dlp", "gallery-dl", "asrx-p2p", "ffmpeg"):
        a = arm_m / name
        x = x64_m / name
        dst = uni_m / name
        if a.is_file() and x.is_file():
            try:
                subprocess.check_call(["lipo", "-create", str(a), str(x), "-output", str(dst)])
                make_executable(dst)
                continue
            except Exception:
                pass
        if a.is_file():
            shutil.copy2(a, dst)
            make_executable(dst)
    for matrix_name in ("TorrServer-darwin-arm64", "TorrServer-darwin-amd64"):
        src = (arm_m / matrix_name) if "arm64" in matrix_name else (x64_m / matrix_name)
        if src.is_file():
            shutil.copy2(src, uni_m / matrix_name)
            make_executable(uni_m / matrix_name)
    for dylib in arm_m.glob("*.dylib*"):
        if dylib.is_file():
            dst = uni_m / dylib.name
            shutil.copy2(dylib, dst)
            make_executable(dst)
    data_src = arm_app / "Contents" / "Resources" / "data"
    if data_src.is_dir():
        data_dst = uni_app / "Contents" / "Resources" / "data"
        shutil.copytree(data_src, data_dst, dirs_exist_ok=True)


def main() -> None:
    parser = argparse.ArgumentParser()
    sub = parser.add_subparsers(dest="cmd", required=True)
    p_arch = sub.add_parser("bundle")
    p_arch.add_argument("--arch", choices=("arm64", "x64"), required=True)
    p_arch.add_argument("--app", type=Path, required=True)
    p_merge = sub.add_parser("merge-universal")
    p_merge.add_argument("--arm-app", type=Path, required=True)
    p_merge.add_argument("--x64-app", type=Path, required=True)
    p_merge.add_argument("--uni-app", type=Path, required=True)
    args = parser.parse_args()
    if args.cmd == "bundle":
        bundle_arch(args.arch, args.app)
    else:
        merge_universal(args.arm_app, args.x64_app, args.uni_app)


if __name__ == "__main__":
    main()
