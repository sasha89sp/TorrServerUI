#!/usr/bin/env python3
"""
Applies AsrX native Android overlay (Kotlin services/activities/bridge, XML resources),
Gradle dependencies (Media3 ExoPlayer, AndroidX WebKit ProxyController, youtubedl-android + FFmpeg,
hev-socks5-tunnel.aar), ABI/packaging settings, and AndroidManifest.xml entries onto `src-tauri/gen/android`.
Safe & idempotent across repeated CI runs.
"""
import pathlib
import re
import shutil

ROOT = pathlib.Path(__file__).resolve().parents[2]
OVERLAY_APP = ROOT / "src-tauri" / "android-overlay" / "app"
GEN_ANDROID = ROOT / "src-tauri" / "gen" / "android"
GEN_APP = GEN_ANDROID / "app"


def copy_overlay_files() -> None:
    if not OVERLAY_APP.is_dir():
        raise SystemExit(f"Missing android-overlay directory: {OVERLAY_APP}")
    copied = 0
    for src in OVERLAY_APP.rglob("*"):
        if not src.is_file():
            continue
        rel = src.relative_to(OVERLAY_APP)
        dst = GEN_APP / rel
        dst.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(src, dst)
        copied += 1
    print(f"Copied {copied} Android overlay files into {GEN_APP}")


def patch_repositories() -> None:
    for rel in ["settings.gradle", "settings.gradle.kts", "build.gradle", "build.gradle.kts"]:
        p = GEN_ANDROID / rel
        if not p.is_file():
            continue
        txt = p.read_text(encoding="utf-8")
        if "jitpack.io" in txt:
            continue
        if "mavenCentral()" in txt:
            repo_line = 'maven { url = uri("https://jitpack.io") }' if p.name.endswith(".kts") else 'maven { url "https://jitpack.io" }'
            txt_new = txt.replace("mavenCentral()", f"mavenCentral()\n        {repo_line}")
            if txt_new != txt:
                p.write_text(txt_new, encoding="utf-8")
                print(f"Added JitPack repo to {p}")


def patch_app_gradle() -> None:
    gradle = GEN_APP / "build.gradle.kts"
    if not gradle.is_file():
        print(f"Warning: {gradle} not found")
        return
    txt = gradle.read_text(encoding="utf-8")

    if "useLegacyPackaging" not in txt:
        pkg_block = (
            "\n    packaging {\n"
            "        jniLibs {\n"
            "            useLegacyPackaging = true\n"
            "        }\n"
            "    }\n"
        )
        txt, n = re.subn(r"(android\s*\{)", r"\1" + pkg_block, txt, count=1)
        if not n:
            print("Warning: could not inject packaging.jniLibs block")

    if "abiFilters" not in txt:
        abi_block = '\n        ndk {\n            abiFilters += listOf("arm64-v8a")\n        }\n'
        txt, _ = re.subn(r"(defaultConfig\s*\{)", r"\1" + abi_block, txt, count=1)

    extra_deps = [
        '    implementation("androidx.media3:media3-exoplayer:1.4.1")',
        '    implementation("androidx.media3:media3-ui:1.4.1")',
        '    implementation("androidx.media3:media3-common:1.4.1")',
        '    implementation("androidx.media3:media3-datasource:1.4.1")',
        '    implementation("androidx.webkit:webkit:1.14.0")',
        '    implementation("io.github.junkfood02.youtubedl-android:library:0.18.1")',
        '    implementation("io.github.junkfood02.youtubedl-android:ffmpeg:0.18.1")',
    ]
    libs_dir = GEN_APP / "libs"
    if any(libs_dir.glob("*.aar")):
        extra_deps.append('    implementation(fileTree(mapOf("dir" to "libs", "include" to listOf("*.aar", "*.jar"))))')

    missing = [d for d in extra_deps if d.strip() not in txt]
    if missing:
        block = "\n" + "\n".join(missing) + "\n"
        txt, n = re.subn(r"(dependencies\s*\{)", r"\1" + block, txt, count=1)
        if not n:
            txt += "\ndependencies {" + block + "}\n"

    gradle.write_text(txt, encoding="utf-8")
    print(f"Patched {gradle}")


def patch_manifest() -> None:
    manifest = GEN_APP / "src" / "main" / "AndroidManifest.xml"
    if not manifest.is_file():
        print(f"Warning: {manifest} not found")
        return
    txt = manifest.read_text(encoding="utf-8")

    perms = [
        "android.permission.INTERNET",
        "android.permission.ACCESS_NETWORK_STATE",
        "android.permission.ACCESS_WIFI_STATE",
        "android.permission.WAKE_LOCK",
        "android.permission.FOREGROUND_SERVICE",
        "android.permission.FOREGROUND_SERVICE_DATA_SYNC",
        "android.permission.POST_NOTIFICATIONS",
        "android.permission.REQUEST_INSTALL_PACKAGES",
    ]
    for perm in perms:
        if perm not in txt:
            txt = txt.replace("<application", f'    <uses-permission android:name="{perm}" />\n    <application', 1)

    # Ensure application attributes
    txt = re.sub(r'\s*android:extractNativeLibs="[^"]*"', "", txt)
    for attr, val in [
        ("android:usesCleartextTraffic", "true"),
        ("android:requestLegacyExternalStorage", "true"),
    ]:
        if attr in txt:
            txt = re.sub(rf'{re.escape(attr)}="[^"]*"', f'{attr}="{val}"', txt)
        else:
            txt = txt.replace("<application", f'<application {attr}="{val}"', 1)

    # Ensure components inside </application>
    components = []
    if "AsrxForegroundService" not in txt:
        components.append(
            '        <service\n'
            '            android:name=".AsrxForegroundService"\n'
            '            android:enabled="true"\n'
            '            android:exported="false"\n'
            '            android:foregroundServiceType="dataSync" />'
        )
    if "AsrxVpnService" not in txt:
        components.append(
            '        <service\n'
            '            android:name=".AsrxVpnService"\n'
            '            android:enabled="true"\n'
            '            android:exported="false"\n'
            '            android:permission="android.permission.BIND_VPN_SERVICE">\n'
            '            <intent-filter>\n'
            '                <action android:name="android.net.VpnService" />\n'
            '            </intent-filter>\n'
            '        </service>'
        )
    if "ExoPlayerActivity" not in txt:
        components.append(
            '        <activity\n'
            '            android:name=".ExoPlayerActivity"\n'
            '            android:exported="false"\n'
            '            android:configChanges="orientation|screenSize|keyboardHidden|screenLayout|smallestScreenSize"\n'
            '            android:theme="@android:style/Theme.Black.NoTitleBar.Fullscreen" />'
        )
    if "WebViewActivity" not in txt:
        components.append(
            '        <activity\n'
            '            android:name=".WebViewActivity"\n'
            '            android:exported="false"\n'
            '            android:configChanges="orientation|screenSize|keyboardHidden|screenLayout|smallestScreenSize" />'
        )
    if "androidx.core.content.FileProvider" not in txt:
        components.append(
            '        <provider\n'
            '            android:name="androidx.core.content.FileProvider"\n'
            '            android:authorities="${applicationId}.fileprovider"\n'
            '            android:exported="false"\n'
            '            android:grantUriPermissions="true">\n'
            '            <meta-data\n'
            '                android:name="android.support.FILE_PROVIDER_PATHS"\n'
            '                android:resource="@xml/file_paths" />\n'
            '        </provider>'
        )
    if components:
        txt = txt.replace("</application>", "\n".join(components) + "\n    </application>", 1)

    manifest.write_text(txt, encoding="utf-8")
    print(f"Patched {manifest}")


def main() -> None:
    copy_overlay_files()
    patch_repositories()
    patch_app_gradle()
    patch_manifest()


if __name__ == "__main__":
    main()
