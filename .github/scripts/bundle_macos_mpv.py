#!/usr/bin/env python3
"""Bundles Homebrew libmpv.2.dylib and its transitive non-system dylibs into a macOS .app."""

import argparse
import collections
import os
import shutil
import subprocess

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


def bundle_mpv(src_dylib, app_dir, brew_prefix, bin_src=None):
    fw_dir = os.path.join(app_dir, "Contents", "Frameworks")
    macos_dir = os.path.join(app_dir, "Contents", "MacOS")
    os.makedirs(fw_dir, exist_ok=True)
    os.makedirs(macos_dir, exist_ok=True)

    search_roots = [
        os.path.join(brew_prefix, "opt"),
        os.path.join(brew_prefix, "lib"),
        os.path.join(brew_prefix, "Cellar"),
    ]
    dylib_index = find_all_dylibs(search_roots)

    src_real = os.path.realpath(src_dylib)
    root_base = "libmpv.2.dylib"
    root_dst = os.path.join(fw_dir, root_base)
    shutil.copy2(src_real, root_dst)
    os.chmod(root_dst, 0o755)

    copied = {root_base: root_dst}
    existing = {
        name: os.path.join(fw_dir, name)
        for name in os.listdir(fw_dir)
        if os.path.isfile(os.path.join(fw_dir, name))
    }
    queue = collections.deque([(root_dst, os.path.dirname(src_real))])

    mpv_bin_dst = None
    if bin_src and os.path.isfile(bin_src):
        mpv_bin_real = os.path.realpath(bin_src)
        mpv_bin_dst = os.path.join(macos_dir, "mpv")
        shutil.copy2(mpv_bin_real, mpv_bin_dst)
        os.chmod(mpv_bin_dst, 0o755)
        queue.append((mpv_bin_dst, os.path.dirname(mpv_bin_real)))

    while queue:
        macho_path, orig_dir = queue.popleft()
        self_base = os.path.basename(macho_path)
        for dep in get_macho_deps(macho_path):
            if is_system_lib(dep):
                continue
            dep_base = os.path.basename(dep)
            if dep_base == self_base:
                continue
            if dep_base in copied or dep_base in existing:
                continue
            resolved = resolve_dep_file(dep, dylib_index, orig_dir)
            if not resolved:
                raise RuntimeError(f"Missing dylib '{dep}' required by {macho_path}")
            target = os.path.join(fw_dir, dep_base)
            shutil.copy2(resolved, target)
            os.chmod(target, 0o755)
            copied[dep_base] = target
            queue.append((target, os.path.dirname(resolved)))

    known = set(copied.keys()) | set(existing.keys())
    for base, dylib_path in copied.items():
        run_quiet(["install_name_tool", "-id", f"@loader_path/{base}", dylib_path])
        for dep in get_macho_deps(dylib_path):
            if is_system_lib(dep):
                continue
            dep_base = os.path.basename(dep)
            if dep_base == base:
                continue
            if dep_base in known:
                run_quiet([
                    "install_name_tool",
                    "-change",
                    dep,
                    f"@loader_path/{dep_base}",
                    dylib_path,
                ])

    for dylib_path in copied.values():
        run_quiet(["codesign", "--force", "--sign", "-", dylib_path])

    if mpv_bin_dst:
        for dep in get_macho_deps(mpv_bin_dst):
            if is_system_lib(dep):
                continue
            dep_base = os.path.basename(dep)
            if dep_base in known:
                run_quiet([
                    "install_name_tool",
                    "-change",
                    dep,
                    f"@executable_path/../Frameworks/{dep_base}",
                    mpv_bin_dst,
                ])
        run_quiet(["codesign", "--force", "--sign", "-", mpv_bin_dst])
        print(f"Bundled standalone mpv executable into {mpv_bin_dst}")

    print(f"Bundled {root_base} with {len(copied) - 1} relocated dependency dylibs into {fw_dir}")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--src", required=True)
    parser.add_argument("--app", required=True)
    parser.add_argument("--brew-prefix", required=True)
    parser.add_argument("--bin-src", required=False, default=None)
    args = parser.parse_args()
    bundle_mpv(args.src, args.app, args.brew_prefix, args.bin_src)


if __name__ == "__main__":
    main()
