#!/usr/bin/env python3
"""Bundles Homebrew mpv / libmpv.2.dylib and all transitive non-system dylibs into macOS .app bundles.

Supports:
  - bundle-arm64: bundles native Homebrew arm64 libmpv.2.dylib + mpv binary into an arm64 .app
  - bundle-arm64-sonoma: fetches macOS 14 Sonoma-compatible arm64 Homebrew bottles for mpv + deps
  - bundle-x64: fetches macOS x86_64 Homebrew bottles for mpv + transitive deps and bundles into an x64 .app
  - merge-universal: lipo-merges arm64 + x86_64 mpv binaries and dylibs into a universal .app
"""

import argparse
import collections
import json
import os
import re
import shutil
import subprocess
import tarfile
import tempfile
import urllib.request

SYSTEM_PREFIXES = ("/System/Library/", "/usr/lib/")
NON_UNIVERSAL_SYSTEM_DYLIBS = {"libhvf.dylib"}


def run(cmd):
    return subprocess.check_output(cmd, text=True)


def run_quiet(cmd):
    subprocess.check_call(cmd)


def is_system_lib(path):
    base = os.path.basename(path)
    if base in NON_UNIVERSAL_SYSTEM_DYLIBS:
        return False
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


def get_macho_dep_versions(path, dep_basename):
    out = run(["otool", "-L", path])
    for line in out.splitlines()[1:]:
        stripped = line.strip()
        if not stripped:
            continue
        dep = stripped.split(" (", 1)[0].strip()
        if os.path.basename(dep) == dep_basename:
            compat_m = re.search(r"compatibility version\s+([0-9.]+)", stripped)
            curr_m = re.search(r"current version\s+([0-9.]+)", stripped)
            return (
                compat_m.group(1) if compat_m else "1.0.0",
                curr_m.group(1) if curr_m else "1.0.0",
            )
    return ("1.0.0", "1.0.0")


def get_macho_archs(path):
    try:
        out = run(["lipo", "-archs", path]).split()
        if out:
            return out
    except Exception:
        pass
    return ["arm64"]


def get_hvf_undefined_symbols(paths):
    syms = set()
    for p in paths:
        try:
            out = run(["nm", "-u", p])
        except Exception:
            continue
        for line in out.splitlines():
            parts = line.strip().split()
            if not parts:
                continue
            sym = parts[-1]
            if sym.startswith("_HVF_"):
                syms.add(sym[1:])
            elif sym.startswith("HVF_"):
                syms.add(sym)
    if not syms:
        syms.update([
            "HVF_clear_part_cache",
            "HVF_close_part_renderer",
            "HVF_open_part_renderer",
            "HVF_part_renderer_storage_size",
            "HVF_render_current_part",
            "HVF_render_part_axis_count",
            "HVF_set_axis_value",
            "HVF_set_render_part",
        ])
    return sorted(syms)


def build_hvf_stub_dylib(dst_path, referencing_paths):
    syms = get_hvf_undefined_symbols(referencing_paths)
    archs = get_macho_archs(referencing_paths[0])
    compat_ver, curr_ver = get_macho_dep_versions(referencing_paths[0], "libhvf.dylib")
    c_lines = [
        "/* Compatibility stub for Apple libhvf.dylib (FreeType 2.15+ on macOS < 15.4). */",
        "#include <stdint.h>",
        "",
    ]
    for sym in syms:
        ret = "-1" if any(k in sym for k in ("open", "render_current", "set_")) else "0"
        c_lines.append(f"intptr_t {sym}(void) {{ return {ret}; }}")
    c_src = "\n".join(c_lines) + "\n"

    os.makedirs(os.path.dirname(dst_path), exist_ok=True)
    with tempfile.NamedTemporaryFile("w", suffix=".c", delete=False, encoding="utf-8") as tf:
        tf.write(c_src)
        c_path = tf.name
    try:
        cmd = [
            "clang",
            "-dynamiclib",
            "-O2",
            "-mmacosx-version-min=11.0",
            f"-Wl,-compatibility_version,{compat_ver}",
            f"-Wl,-current_version,{curr_ver}",
            "-install_name",
            "@loader_path/libhvf.dylib",
            "-o",
            dst_path,
            c_path,
        ]
        for arch in archs:
            cmd.extend(["-arch", arch])
        run_quiet(cmd)
    finally:
        if os.path.exists(c_path):
            os.remove(c_path)
    os.chmod(dst_path, 0o755)
    run_quiet(["codesign", "--force", "--sign", "-", dst_path])
    print(
        f"Built compatibility stub libhvf.dylib ({','.join(archs)}, {len(syms)} symbols, "
        f"compat={compat_ver}, current={curr_ver}) -> {dst_path}"
    )


def resolve_dep_file(dep, dylib_index, origin_dir):
    base = os.path.basename(dep)
    if base in NON_UNIVERSAL_SYSTEM_DYLIBS:
        return None
    if dep.startswith("@loader_path/"):
        cand = os.path.join(origin_dir, dep[len("@loader_path/"):])
        if os.path.isfile(cand):
            return os.path.realpath(cand)
    if dep.startswith("@executable_path/"):
        rel = dep[len("@executable_path/"):]
        cand = os.path.join(origin_dir, rel)
        if os.path.isfile(cand):
            return os.path.realpath(cand)
    if dep.startswith("@rpath/"):
        if base in dylib_index:
            return dylib_index[base]
    if os.path.isfile(dep) and not is_system_lib(dep):
        return os.path.realpath(dep)
    if base in dylib_index:
        return dylib_index[base]
    return None


def bundle_mpv(src_dylib, app_dir, search_roots, bin_src=None):
    fw_dir = os.path.join(app_dir, "Contents", "Frameworks")
    macos_dir = os.path.join(app_dir, "Contents", "MacOS")
    os.makedirs(fw_dir, exist_ok=True)
    os.makedirs(macos_dir, exist_ok=True)

    dylib_index = find_all_dylibs(search_roots)

    copied = {}
    existing = {
        name: os.path.join(fw_dir, name)
        for name in os.listdir(fw_dir)
        if os.path.isfile(os.path.join(fw_dir, name))
    }
    queue = collections.deque()

    root_base = "libmpv.2.dylib"
    if src_dylib and os.path.isfile(src_dylib):
        src_real = os.path.realpath(src_dylib)
        root_dst = os.path.join(fw_dir, root_base)
        shutil.copy2(src_real, root_dst)
        os.chmod(root_dst, 0o755)
        copied[root_base] = root_dst
        queue.append((root_dst, os.path.dirname(src_real)))

    mpv_bin_dst = None
    if bin_src and os.path.isfile(bin_src):
        mpv_bin_real = os.path.realpath(bin_src)
        mpv_bin_dst = os.path.join(macos_dir, "mpv")
        shutil.copy2(mpv_bin_real, mpv_bin_dst)
        os.chmod(mpv_bin_dst, 0o755)
        queue.append((mpv_bin_dst, os.path.dirname(mpv_bin_real)))

    if not queue:
        raise RuntimeError("Neither libmpv.2.dylib nor mpv binary was provided for bundling")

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
                if dep_base in NON_UNIVERSAL_SYSTEM_DYLIBS:
                    continue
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

    all_fw_dylibs = {}
    for p in copied.values():
        if os.path.isfile(p):
            all_fw_dylibs[os.path.realpath(p)] = p
    for fname in os.listdir(fw_dir):
        if fname.endswith(".dylib") or ".dylib." in fname:
            fp = os.path.join(fw_dir, fname)
            if os.path.isfile(fp):
                all_fw_dylibs.setdefault(os.path.realpath(fp), fp)

    hvf_refs = []
    hvf_fw_targets = []
    for dylib_path in all_fw_dylibs.values():
        deps = get_macho_deps(dylib_path)
        matched = [d for d in deps if os.path.basename(d) == "libhvf.dylib"]
        if matched:
            hvf_refs.append(dylib_path)
            hvf_fw_targets.append((dylib_path, matched))
    if mpv_bin_dst and os.path.isfile(mpv_bin_dst):
        if any(os.path.basename(d) == "libhvf.dylib" for d in get_macho_deps(mpv_bin_dst)):
            hvf_refs.append(mpv_bin_dst)

    if hvf_refs:
        hvf_dst = os.path.join(fw_dir, "libhvf.dylib")
        if not os.path.isfile(hvf_dst):
            build_hvf_stub_dylib(hvf_dst, hvf_refs)
        copied["libhvf.dylib"] = hvf_dst
        known.add("libhvf.dylib")
        for dylib_path, matched_deps in hvf_fw_targets:
            changed = False
            for dep in matched_deps:
                if dep != "@loader_path/libhvf.dylib":
                    run_quiet([
                        "install_name_tool",
                        "-change",
                        dep,
                        "@loader_path/libhvf.dylib",
                        dylib_path,
                    ])
                    print(f"Relocated {dep} -> @loader_path/libhvf.dylib in {os.path.basename(dylib_path)}")
                    changed = True
            if changed:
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

    dep_count = len(copied) - (1 if root_base in copied else 0)
    print(f"Bundled {root_base if root_base in copied else 'mpv'} with {dep_count} relocated dependency dylibs into {fw_dir}")


def fetch_json(url, headers=None):
    hdrs = {"User-Agent": "AsrX-CI/1.6.64"}
    if headers:
        hdrs.update(headers)
    req = urllib.request.Request(url, headers=hdrs)
    with urllib.request.urlopen(req, timeout=60) as resp:
        return json.loads(resp.read().decode("utf-8"))


def download_file(url, dest, headers=None):
    hdrs = {"User-Agent": "AsrX-CI/1.6.64"}
    if headers:
        hdrs.update(headers)
    req = urllib.request.Request(url, headers=hdrs)
    with urllib.request.urlopen(req, timeout=180) as resp, open(dest, "wb") as out:
        shutil.copyfileobj(resp, out)


def extract_tar_gz_safe(tgz_path, dest_dir):
    with tarfile.open(tgz_path, "r:gz") as tf:
        try:
            tf.extractall(dest_dir, filter="data")
        except TypeError:
            tf.extractall(dest_dir)


def get_macho_max_minos(path):
    try:
        out = run(["otool", "-l", path])
    except Exception:
        return None
    matches = re.findall(r"\bminos\s+([0-9]+(?:\.[0-9]+)*)", out)
    if not matches:
        return None
    parsed = []
    for ver in matches:
        parts = ver.split(".")
        major = int(parts[0])
        minor = int(parts[1]) if len(parts) > 1 else 0
        parsed.append((major, minor, ver))
    return max(parsed, key=lambda t: (t[0], t[1]))


def check_dir_minos(paths, max_major=14):
    bad = []
    max_seen = (0, 0, "0")
    for path in paths:
        if not os.path.isfile(path):
            continue
        info = get_macho_max_minos(path)
        if not info:
            continue
        if (info[0], info[1]) > (max_seen[0], max_seen[1]):
            max_seen = info
        if info[0] > max_major:
            bad.append((path, info[2]))
    return max_seen[2], bad


def fetch_mpv_from_homebrew(work_dir, preferred_tags, arch_label):
    os.makedirs(work_dir, exist_ok=True)
    deps_out = run(["brew", "deps", "--union", "mpv"])
    pkgs = ["mpv"] + [line.strip() for line in deps_out.splitlines() if line.strip()]
    seen = []
    for p in pkgs:
        if p not in seen:
            seen.append(p)

    tag_counts = collections.Counter()
    for pkg in seen:
        meta = fetch_json(f"https://formulae.brew.sh/api/formula/{pkg}.json")
        files = meta.get("bottle", {}).get("stable", {}).get("files", {})
        chosen = None
        chosen_tag = None
        for tag in preferred_tags:
            if tag in files:
                chosen = files[tag]
                chosen_tag = tag
                break
        if not chosen:
            raise RuntimeError(f"No {arch_label} macOS bottle found for formula {pkg} (available: {list(files.keys())})")
        tag_counts[chosen_tag] += 1
        if pkg == "mpv" or chosen_tag not in ("arm64_sonoma", "sequoia", "sonoma", "all"):
            print(f"Bottle [{arch_label}] {pkg}: {chosen_tag}")

        url = chosen["url"]
        if "/v2/" in url and "/blobs/" in url:
            repo_part = url.split("/v2/", 1)[1].split("/blobs/", 1)[0]
        else:
            repo_part = f"homebrew/core/{pkg}".replace("@", "%40")
        tok = fetch_json(
            f"https://ghcr.io/token?service=ghcr.io&scope=repository:{repo_part}:pull"
        )["token"]
        tgz = os.path.join(work_dir, f"{pkg.replace('/', '_')}.tar.gz")
        download_file(url, tgz, headers={"Authorization": f"Bearer {tok}"})
        with tarfile.open(tgz, "r:gz") as tf:
            tf.extractall(work_dir)
        os.remove(tgz)

    print(f"Fetched {len(seen)} {arch_label} bottles: {dict(tag_counts)}")
    src_dylib = None
    src_bin = None
    for dirpath, _, filenames in os.walk(work_dir):
        if "libmpv.2.dylib" in filenames and os.path.basename(dirpath) == "lib":
            cand = os.path.join(dirpath, "libmpv.2.dylib")
            if os.path.isfile(cand):
                src_dylib = cand
        if "mpv" in filenames and os.path.basename(dirpath) == "bin":
            cand = os.path.join(dirpath, "mpv")
            if os.path.isfile(cand):
                src_bin = cand
    if not src_dylib:
        raise RuntimeError(f"libmpv.2.dylib not found in unpacked {arch_label} Homebrew bottles")
    return src_dylib, src_bin


def fetch_x64_mpv_from_homebrew(work_dir):
    preferred_tags = [
        "sonoma",
        "ventura",
        "monterey",
        "sequoia",
        "tahoe",
        "x86_64_sonoma",
        "x86_64_ventura",
        "x86_64_sequoia",
        "all",
    ]
    return fetch_mpv_from_homebrew(work_dir, preferred_tags, "x86_64")


def fetch_arm64_sonoma_mpv_from_stolendata(work_dir, max_major=14):
    base_url = "https://laboratory.stolendata.net/~djinn/mpv_osx"
    candidates = [
        "mpv-arm64-latest.tar.gz",
        "mpv-arm64-0.40.0.tar.gz",
        "mpv-arm64-0.39.0.tar.gz",
    ]
    errors = []
    for name in candidates:
        cand_dir = os.path.join(work_dir, name.replace(".tar.gz", ""))
        if os.path.exists(cand_dir):
            shutil.rmtree(cand_dir)
        os.makedirs(cand_dir, exist_ok=True)
        tgz = os.path.join(work_dir, name)
        url = f"{base_url}/{name}"
        try:
            print(f"Trying stolendata macOS arm64 mpv build: {url}")
            download_file(url, tgz)
            extract_tar_gz_safe(tgz, cand_dir)
            os.remove(tgz)
        except Exception as exc:
            errors.append(f"{name}: {exc}")
            if os.path.exists(tgz):
                os.remove(tgz)
            continue

        src_bin = None
        src_dylib = None
        machos = []
        for dirpath, _, filenames in os.walk(cand_dir):
            for fname in filenames:
                full = os.path.join(dirpath, fname)
                if not os.path.isfile(full):
                    continue
                if fname == "mpv" and os.path.basename(dirpath) == "MacOS":
                    src_bin = full
                    machos.append(full)
                elif fname == "libmpv.2.dylib":
                    src_dylib = full
                    machos.append(full)
                elif (fname.endswith(".dylib") or ".dylib." in fname) and not os.path.islink(full):
                    machos.append(full)
        if not src_bin and not src_dylib:
            errors.append(f"{name}: no Contents/MacOS/mpv or libmpv.2.dylib found")
            continue

        max_ver, bad = check_dir_minos(machos, max_major=max_major)
        if bad:
            sample = ", ".join(f"{os.path.basename(p)}={v}" for p, v in bad[:5])
            errors.append(f"{name}: incompatible minos > {max_major} ({sample})")
            print(f"Skipping {name}: {len(bad)} Mach-O files require macOS > {max_major} ({sample})")
            continue

        print(f"Selected stolendata {name}: max_minos={max_ver}, bin={src_bin}, libmpv={src_dylib}")
        return src_dylib, src_bin, cand_dir

    raise RuntimeError("No compatible stolendata arm64 mpv build found: " + "; ".join(errors))


def fetch_arm64_sonoma_mpv_from_homebrew(work_dir):
    try:
        return fetch_arm64_sonoma_mpv_from_stolendata(work_dir, max_major=14)
    except Exception as exc:
        print(f"WARN: stolendata fetch failed ({exc}); falling back to Homebrew bottles")
    preferred_tags = [
        "arm64_sonoma",
        "arm64_ventura",
        "arm64_monterey",
        "all",
    ]
    src_dylib, src_bin = fetch_mpv_from_homebrew(work_dir, preferred_tags, "arm64-sonoma")
    return src_dylib, src_bin, work_dir


def lipo_or_copy(arm_file, x64_file, dst_file):
    os.makedirs(os.path.dirname(dst_file), exist_ok=True)
    has_arm = bool(arm_file and os.path.isfile(arm_file))
    has_x64 = bool(x64_file and os.path.isfile(x64_file))
    if not has_arm and not has_x64:
        return
    if has_arm and has_x64:
        run_quiet(["lipo", "-create", arm_file, x64_file, "-output", dst_file])
    elif has_arm:
        shutil.copy2(arm_file, dst_file)
    else:
        shutil.copy2(x64_file, dst_file)
    os.chmod(dst_file, 0o755)
    run_quiet(["codesign", "--force", "--sign", "-", dst_file])


def is_fat_macho(path):
    try:
        out = run(["lipo", "-archs", path]).split()
        return len(out) >= 2
    except Exception:
        return False


def merge_universal(arm_app, x64_app, uni_app):
    arm_bin = os.path.join(arm_app, "Contents", "MacOS", "mpv")
    x64_bin = os.path.join(x64_app, "Contents", "MacOS", "mpv")
    uni_bin = os.path.join(uni_app, "Contents", "MacOS", "mpv")
    lipo_or_copy(arm_bin, x64_bin, uni_bin)

    arm_fw = os.path.join(arm_app, "Contents", "Frameworks")
    x64_fw = os.path.join(x64_app, "Contents", "Frameworks")
    uni_fw = os.path.join(uni_app, "Contents", "Frameworks")
    os.makedirs(uni_fw, exist_ok=True)

    arm_libs = set(os.listdir(arm_fw)) if os.path.isdir(arm_fw) else set()
    x64_libs = set(os.listdir(x64_fw)) if os.path.isdir(x64_fw) else set()
    for name in sorted(arm_libs | x64_libs):
        dst = os.path.join(uni_fw, name)
        if os.path.isfile(dst) and is_fat_macho(dst):
            continue
        arm_f = os.path.join(arm_fw, name) if name in arm_libs else None
        x64_f = os.path.join(x64_fw, name) if name in x64_libs else None
        lipo_or_copy(arm_f, x64_f, dst)


def report_macho_minos(app_dir, max_major=14):
    targets = [os.path.join("Contents", "MacOS", "mpv")]
    fw_dir = os.path.join(app_dir, "Contents", "Frameworks")
    if os.path.isdir(fw_dir):
        for name in sorted(os.listdir(fw_dir)):
            if name.endswith(".dylib") or ".dylib." in name:
                targets.append(os.path.join("Contents", "Frameworks", name))
    bad = []
    checked = 0
    for rel in targets:
        path = os.path.join(app_dir, rel)
        if not os.path.isfile(path):
            continue
        checked += 1
        info = get_macho_max_minos(path)
        if not info:
            continue
        if info[0] > max_major:
            bad.append((rel, info[2]))
            print(f"WARN: {rel} minos={info[2]} (> macOS {max_major}; may fail to launch on older macOS)")
    print(f"INFO: minos check scanned {checked} Mach-O files, incompatible={len(bad)}")


def main():
    parser = argparse.ArgumentParser()
    sub = parser.add_subparsers(dest="cmd", required=True)

    p_arm = sub.add_parser("bundle-arm64")
    p_arm.add_argument("--src", required=True)
    p_arm.add_argument("--app", required=True)
    p_arm.add_argument("--brew-prefix", required=True)
    p_arm.add_argument("--bin-src", required=False, default=None)

    p_arm_sonoma = sub.add_parser("bundle-arm64-sonoma")
    p_arm_sonoma.add_argument("--app", required=True)
    p_arm_sonoma.add_argument("--work-dir", default="/tmp/brew-mpv-arm64-sonoma")

    p_x64 = sub.add_parser("bundle-x64")
    p_x64.add_argument("--app", required=True)
    p_x64.add_argument("--work-dir", default="/tmp/brew-mpv-x64")

    p_uni = sub.add_parser("merge-universal")
    p_uni.add_argument("--arm-app", required=True)
    p_uni.add_argument("--x64-app", required=True)
    p_uni.add_argument("--uni-app", required=True)

    args = parser.parse_args()
    if args.cmd == "bundle-arm64":
        roots = [
            os.path.join(args.brew_prefix, "opt"),
            os.path.join(args.brew_prefix, "lib"),
            os.path.join(args.brew_prefix, "Cellar"),
        ]
        bundle_mpv(args.src, args.app, roots, args.bin_src)
        report_macho_minos(args.app)
    elif args.cmd == "bundle-arm64-sonoma":
        if os.path.exists(args.work_dir):
            shutil.rmtree(args.work_dir)
        os.makedirs(args.work_dir, exist_ok=True)
        src_dylib, src_bin, search_root = fetch_arm64_sonoma_mpv_from_homebrew(args.work_dir)
        bundle_mpv(src_dylib, args.app, [search_root], src_bin)
        report_macho_minos(args.app)
        shutil.rmtree(args.work_dir, ignore_errors=True)
    elif args.cmd == "bundle-x64":
        if os.path.exists(args.work_dir):
            shutil.rmtree(args.work_dir)
        src_dylib, src_bin = fetch_x64_mpv_from_homebrew(args.work_dir)
        bundle_mpv(src_dylib, args.app, [args.work_dir], src_bin)
        report_macho_minos(args.app)
        shutil.rmtree(args.work_dir, ignore_errors=True)
    elif args.cmd == "merge-universal":
        merge_universal(args.arm_app, args.x64_app, args.uni_app)
        print(f"Merged universal mpv + Frameworks into {args.uni_app}")


if __name__ == "__main__":
    main()
