#!/usr/bin/env python3
"""Bundles Homebrew aria2c and all transitive non-system dylibs cleanly into a macOS .app bundle."""

import argparse
import collections
import json
import os
import shutil
import subprocess
import tarfile
import urllib.request


SYSTEM_PREFIXES = ("/System/Library/", "/usr/lib/")


def run(cmd):
    return subprocess.check_output(cmd, text=True)


def run_quiet(cmd):
    subprocess.check_call(cmd)


def is_system_lib(path):
    return path.startswith(SYSTEM_PREFIXES)


def find_all_dylibs(roots):
    index = {}
    for root in roots:
        if not root or not os.path.isdir(root):
            continue
        for dirpath, _, filenames in os.walk(root):
            for name in filenames:
                if name.endswith(".dylib") or ".dylib." in name:
                    full = os.path.join(dirpath, name)
                    if os.path.isfile(full):
                        index.setdefault(name, os.path.realpath(full))
    return index


def get_macho_deps(path):
    out = run(["otool", "-L", path])
    deps = []
    for line in out.splitlines()[1:]:
        stripped = line.strip()
        if not stripped:
            continue
        dep = stripped.split(" (", 1)[0].strip()
        if dep:
            deps.append(dep)
    return deps


def resolve_dep_file(dep, dylib_index, origin_dir):
    if dep.startswith("@loader_path/"):
        cand = os.path.join(origin_dir, dep[len("@loader_path/"):])
        if os.path.isfile(cand):
            return os.path.realpath(cand)
    if dep.startswith("@rpath/"):
        base = os.path.basename(dep)
        if base in dylib_index:
            return dylib_index[base]
    if os.path.isfile(dep) and not is_system_lib(dep):
        return os.path.realpath(dep)
    base = os.path.basename(dep)
    if base in dylib_index:
        return dylib_index[base]
    return None


def bundle_binary_and_dylibs(src_bin, app_dir, search_roots):
    macos_dir = os.path.join(app_dir, "Contents", "MacOS")
    fw_dir = os.path.join(app_dir, "Contents", "Frameworks")
    os.makedirs(macos_dir, exist_ok=True)
    os.makedirs(fw_dir, exist_ok=True)

    dst_bin = os.path.join(macos_dir, "aria2c")
    shutil.copy2(os.path.realpath(src_bin), dst_bin)
    os.chmod(dst_bin, 0o755)

    dylib_index = find_all_dylibs(search_roots)
    copied = {}
    queue = collections.deque([(dst_bin, os.path.dirname(os.path.realpath(src_bin)), True)])

    while queue:
        macho_path, orig_dir, is_exec = queue.popleft()
        self_base = os.path.basename(macho_path)
        for dep in get_macho_deps(macho_path):
            if is_system_lib(dep):
                continue
            dep_base = os.path.basename(dep)
            if not is_exec and dep_base == self_base:
                continue
            if dep_base not in copied:
                resolved = resolve_dep_file(dep, dylib_index, orig_dir)
                if not resolved:
                    raise RuntimeError(f"Unable to locate dylib dependency '{dep}' referenced by {macho_path}")
                target_dylib = os.path.join(fw_dir, dep_base)
                shutil.copy2(resolved, target_dylib)
                os.chmod(target_dylib, 0o755)
                copied[dep_base] = target_dylib
                queue.append((target_dylib, os.path.dirname(resolved), False))

    for dep in get_macho_deps(dst_bin):
        if is_system_lib(dep):
            continue
        dep_base = os.path.basename(dep)
        if dep_base in copied:
            run_quiet(["install_name_tool", "-change", dep, f"@loader_path/../Frameworks/{dep_base}", dst_bin])

    for base, dylib_path in copied.items():
        run_quiet(["install_name_tool", "-id", f"@loader_path/{base}", dylib_path])
        for dep in get_macho_deps(dylib_path):
            if is_system_lib(dep):
                continue
            dep_base = os.path.basename(dep)
            if dep_base == base:
                continue
            if dep_base in copied:
                run_quiet(["install_name_tool", "-change", dep, f"@loader_path/{dep_base}", dylib_path])

    for dylib_path in copied.values():
        run_quiet(["codesign", "--force", "--sign", "-", dylib_path])
    run_quiet(["codesign", "--force", "--sign", "-", dst_bin])
    return len(copied)


def fetch_json(url, headers=None):
    req = urllib.request.Request(url, headers=headers or {})
    with urllib.request.urlopen(req, timeout=60) as resp:
        return json.loads(resp.read().decode("utf-8"))


def download_file(url, dest, headers=None):
    req = urllib.request.Request(url, headers=headers or {})
    with urllib.request.urlopen(req, timeout=180) as resp, open(dest, "wb") as out:
        shutil.copyfileobj(resp, out)


def fetch_x64_aria2_from_homebrew(work_dir):
    os.makedirs(work_dir, exist_ok=True)
    deps_out = run(["brew", "deps", "--union", "aria2"])
    pkgs = ["aria2"] + [line.strip() for line in deps_out.splitlines() if line.strip()]
    seen = []
    for p in pkgs:
        if p not in seen:
            seen.append(p)

    preferred_tags = ["sequoia", "sonoma", "ventura", "monterey", "x86_64_sequoia"]
    for pkg in seen:
        meta = fetch_json(f"https://formulae.brew.sh/api/formula/{pkg}.json")
        files = meta.get("bottle", {}).get("stable", {}).get("files", {})
        chosen = None
        for tag in preferred_tags:
            if tag in files:
                chosen = files[tag]
                break
        if not chosen:
            raise RuntimeError(f"No x86_64 macOS bottle found for formula {pkg}")

        repo_path = f"homebrew/core/{pkg}".replace("@", "%40")
        url = chosen["url"]
        if "/homebrew/core/" in url:
            repo_part = url.split("/v2/", 1)[1].split("/blobs/", 1)[0]
        else:
            repo_part = repo_path
        tok = fetch_json(f"https://ghcr.io/token?service=ghcr.io&scope=repository:{repo_part}:pull")["token"]
        tgz = os.path.join(work_dir, f"{pkg.replace('/', '_')}.tar.gz")
        download_file(url, tgz, headers={"Authorization": f"Bearer {tok}"})
        with tarfile.open(tgz, "r:gz") as tf:
            tf.extractall(work_dir)
        os.remove(tgz)

    for dirpath, _, filenames in os.walk(work_dir):
        if "aria2c" in filenames:
            cand = os.path.join(dirpath, "aria2c")
            if os.path.isfile(cand) and os.path.basename(dirpath) == "bin":
                return cand
    raise RuntimeError("aria2c binary not found in unpacked x86_64 Homebrew bottles")


def merge_universal(arm_app, x64_app, uni_app):
    arm_bin = os.path.join(arm_app, "Contents", "MacOS", "aria2c")
    x64_bin = os.path.join(x64_app, "Contents", "MacOS", "aria2c")
    uni_bin = os.path.join(uni_app, "Contents", "MacOS", "aria2c")
    os.makedirs(os.path.dirname(uni_bin), exist_ok=True)
    run_quiet(["lipo", "-create", arm_bin, x64_bin, "-output", uni_bin])
    os.chmod(uni_bin, 0o755)

    arm_fw = os.path.join(arm_app, "Contents", "Frameworks")
    x64_fw = os.path.join(x64_app, "Contents", "Frameworks")
    uni_fw = os.path.join(uni_app, "Contents", "Frameworks")
    os.makedirs(uni_fw, exist_ok=True)

    arm_libs = set(os.listdir(arm_fw)) if os.path.isdir(arm_fw) else set()
    x64_libs = set(os.listdir(x64_fw)) if os.path.isdir(x64_fw) else set()
    for name in sorted(arm_libs | x64_libs):
        dst = os.path.join(uni_fw, name)
        if name in arm_libs and name in x64_libs:
            run_quiet(["lipo", "-create", os.path.join(arm_fw, name), os.path.join(x64_fw, name), "-output", dst])
        elif name in arm_libs:
            shutil.copy2(os.path.join(arm_fw, name), dst)
        else:
            shutil.copy2(os.path.join(x64_fw, name), dst)
        os.chmod(dst, 0o755)
        run_quiet(["codesign", "--force", "--sign", "-", dst])
    run_quiet(["codesign", "--force", "--sign", "-", uni_bin])


def main():
    parser = argparse.ArgumentParser()
    sub = parser.add_subparsers(dest="cmd", required=True)

    p_arm = sub.add_parser("bundle-arm64")
    p_arm.add_argument("--src", required=True)
    p_arm.add_argument("--app", required=True)
    p_arm.add_argument("--brew-prefix", default="/opt/homebrew")

    p_x64 = sub.add_parser("bundle-x64")
    p_x64.add_argument("--app", required=True)
    p_x64.add_argument("--work-dir", default="/tmp/brew-x64")

    p_uni = sub.add_parser("merge-universal")
    p_uni.add_argument("--arm-app", required=True)
    p_uni.add_argument("--x64-app", required=True)
    p_uni.add_argument("--uni-app", required=True)

    args = parser.parse_args()
    if args.cmd == "bundle-arm64":
        roots = [
            os.path.join(args.brew_prefix, "opt"),
            os.path.join(args.brew_prefix, "Cellar"),
            os.path.join(args.brew_prefix, "lib"),
        ]
        n = bundle_binary_and_dylibs(args.src, args.app, roots)
        print(f"Bundled arm64 aria2c + {n} dylibs into {args.app}")
    elif args.cmd == "bundle-x64":
        if os.path.exists(args.work_dir):
            shutil.rmtree(args.work_dir)
        src = fetch_x64_aria2_from_homebrew(args.work_dir)
        n = bundle_binary_and_dylibs(src, args.app, [args.work_dir])
        print(f"Bundled x86_64 aria2c + {n} dylibs into {args.app}")
    elif args.cmd == "merge-universal":
        merge_universal(args.arm_app, args.x64_app, args.uni_app)
        print(f"Merged universal aria2c + Frameworks into {args.uni_app}")


if __name__ == "__main__":
    main()
