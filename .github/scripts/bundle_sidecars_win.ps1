param(
    [string]$Stage = "dist-win-x64"
)

$ErrorActionPreference = "Continue"
$ProgressPreference = "SilentlyContinue"
New-Item -ItemType Directory -Force -Path $Stage | Out-Null
$headers = @{ "User-Agent" = "AsrX-CI/1.0" }
$tmpRoot = Join-Path $env:TEMP ("asrx-sidecars-" + [guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Force -Path $tmpRoot | Out-Null

function Test-ValidBin([string]$Path, [int]$MinBytes) {
    return (Test-Path $Path) -and ((Get-Item $Path -ErrorAction SilentlyContinue).Length -ge $MinBytes)
}

function Save-ValidatedFile([string]$Url, [string]$Dest, [int]$MinBytes = 50000) {
    try {
        Invoke-WebRequest -Uri $Url -OutFile $Dest -Headers $headers -TimeoutSec 120
        $len = (Get-Item $Dest -ErrorAction Stop).Length
        if ($len -lt $MinBytes) {
            Remove-Item $Dest -Force -ErrorAction SilentlyContinue
            Write-Warning "Skipping $Dest (too small: $len bytes from $Url)"
            return $false
        }
        Write-Host "Bundled $Dest ($len bytes)"
        return $true
    } catch {
        Write-Warning "Failed downloading $Url -> $($_.Exception.Message)"
        return $false
    }
}

function Extract-BinaryFromArchive([string]$ArchivePath, [string]$ExePattern, [string]$OutPath, [int]$MinBytes = 100000) {
    $ext = Join-Path $tmpRoot ("ext-" + [guid]::NewGuid().ToString("N"))
    New-Item -ItemType Directory -Force -Path $ext | Out-Null
    if ($ArchivePath -match '\.zip$') {
        if (Get-Command 7z -ErrorAction SilentlyContinue) {
            & 7z x $ArchivePath -o"$ext" -y | Out-Null
        } else {
            Expand-Archive -Path $ArchivePath -DestinationPath $ext -Force
        }
    } elseif ($ArchivePath -match '\.(tar\.gz|tgz)$') {
        tar -xzf $ArchivePath -C $ext
    } else {
        Copy-Item $ArchivePath $OutPath -Force
        return (Test-ValidBin $OutPath $MinBytes)
    }
    $found = Get-ChildItem -Path $ext -Recurse -File -Filter $ExePattern | Where-Object { $_.Length -ge $MinBytes } | Select-Object -First 1
    if ($found) {
        Copy-Item $found.FullName $OutPath -Force
        Write-Host "Extracted $(Split-Path $OutPath -Leaf) ($($found.Length) bytes) from $(Split-Path $ArchivePath -Leaf)"
        return $true
    }
    Write-Warning "$ExePattern not found inside $(Split-Path $ArchivePath -Leaf)"
    return $false
}

function Bundle-FromZipOrExe([string]$Repo, [string]$Pattern, [string]$ExePattern, [string]$OutName, [int]$MinBytes = 100000, [bool]$ScanRecent = $false, [string]$ExcludePattern = '\.(msi|sha256|sig|asc)$') {
    $outPath = Join-Path $Stage $OutName
    if (Test-ValidBin $outPath $MinBytes) {
        Write-Host "Already present: $OutName"
        return $true
    }
    try {
        $apiUrl = if ($ScanRecent) {
            "https://api.github.com/repos/$Repo/releases?per_page=10"
        } else {
            "https://api.github.com/repos/$Repo/releases/latest"
        }
        $raw = Invoke-RestMethod -Uri $apiUrl -Headers $headers -TimeoutSec 30
        $releases = if ($raw -is [array]) { $raw } else { @($raw) }
        foreach ($rel in $releases) {
            if (-not $rel.assets) { continue }
            $asset = $rel.assets | Where-Object {
                $_.name -match $Pattern -and $_.name -notmatch $ExcludePattern
            } | Select-Object -First 1
            if (-not $asset) { continue }
            $dl = Join-Path $tmpRoot $asset.name
            if (-not (Save-ValidatedFile $asset.browser_download_url $dl $MinBytes)) {
                continue
            }
            if (Extract-BinaryFromArchive $dl $ExePattern $outPath $MinBytes) {
                return $true
            }
        }
        Write-Warning "No matching asset ('$Pattern') extracted from $Repo"
        return $false
    } catch {
        Write-Warning "Skipping $OutName from $Repo`: $($_.Exception.Message)"
        return $false
    }
}

# 1. MatriX (TorrServer)
$matrixPath = Join-Path $Stage "TorrServer-windows-amd64.exe"
if (-not (Test-ValidBin $matrixPath 5000000)) {
    Save-ValidatedFile "https://github.com/YouROK/TorrServer/releases/latest/download/TorrServer-windows-amd64.exe" $matrixPath 5000000 | Out-Null
}

# 2. aria2c
Bundle-FromZipOrExe "aria2/aria2" "win-64bit.*\.zip$" "aria2c.exe" "aria2c.exe" 500000 | Out-Null

# 3. rqbit (handles standalone exe, windows-x86_64, and Rust target triple x86_64-pc-windows-msvc; skips .msi)
$rqbitPath = Join-Path $Stage "rqbit.exe"
if (-not (Test-ValidBin $rqbitPath 1000000)) {
    $rqbitPattern = '^rqbit.*\.(exe|zip|tar\.gz|tgz)$|(windows|win).*(x86_64|amd64|x64).*\.(zip|exe|tar\.gz|tgz)$|(x86_64|amd64|x64).*(windows|win).*\.(zip|exe|tar\.gz|tgz)$'
    if (-not (Save-ValidatedFile "https://github.com/ikatson/rqbit/releases/latest/download/rqbit.exe" $rqbitPath 1000000)) {
        if (-not (Bundle-FromZipOrExe "ikatson/rqbit" '^rqbit.*\.exe$' "rqbit.exe" "rqbit.exe" 1000000 $true)) {
            if (-not (Bundle-FromZipOrExe "ikatson/rqbit" $rqbitPattern "rqbit.exe" "rqbit.exe" 1000000 $true '(desktop|\.(msi|sha256|sig|asc)$)')) {
                Bundle-FromZipOrExe "ikatson/rqbit" $rqbitPattern "*rqbit*.exe" "rqbit.exe" 1000000 $true '\.(msi|sha256|sig|asc)$' | Out-Null
            }
        }
    }
}

# 4. AmneziaWG / wireproxy
if (-not (Bundle-FromZipOrExe "bropines/awg-wireproxy" "windows.*(amd64|x86_64|x64).*\.(zip|tar\.gz|exe)$" "*wireproxy*.exe" "wireproxy.exe" 500000)) {
    Bundle-FromZipOrExe "windtf/wireproxy" "windows.*(amd64|x86_64|x64).*\.(zip|tar\.gz|exe)$" "*wireproxy*.exe" "wireproxy.exe" 500000 | Out-Null
}

# 5. yt-dlp
$ytPath = Join-Path $Stage "yt-dlp.exe"
if (-not (Test-ValidBin $ytPath 2000000)) {
    Save-ValidatedFile "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe" $ytPath 2000000 | Out-Null
}

# 6. Tor Expert Bundle (tor.exe + lyrebird.exe + geoip)
$torPath = Join-Path $Stage "tor.exe"
$lyrePath = Join-Path $Stage "lyrebird.exe"
if (-not ((Test-ValidBin $torPath 500000) -and (Test-ValidBin $lyrePath 500000))) {
    $torVersions = [System.Collections.Generic.List[string]]::new()
    try {
        $meta = Invoke-RestMethod -Uri "https://aus1.torproject.org/torbrowser/update_3/release/downloads.json" -Headers $headers -TimeoutSec 30
        if ($meta.version -and ($meta.version -match '^\d+\.\d+(?:\.\d+)?$')) {
            $torVersions.Add($meta.version)
        }
    } catch {
        Write-Warning "Tor metadata JSON lookup failed: $($_.Exception.Message)"
    }
    try {
        $idx = (Invoke-WebRequest -Uri "https://dist.torproject.org/torbrowser/" -Headers $headers -TimeoutSec 30).Content
        $foundVers = [regex]::Matches($idx, 'href="(\d+\.\d+(?:\.\d+)?)/"') | ForEach-Object { $_.Groups[1].Value } | Sort-Object { [version]$_ } -Descending | Select-Object -Unique -First 3
        foreach ($v in $foundVers) {
            if (-not $torVersions.Contains($v)) { $torVersions.Add($v) }
        }
    } catch {
        Write-Warning "Tor directory listing failed: $($_.Exception.Message)"
    }
    if (-not $torVersions.Contains("16.0.4")) { $torVersions.Add("16.0.4") }

    $torDone = $false
    foreach ($ver in $torVersions) {
        if ($torDone) { break }
        $tarPath = Join-Path $tmpRoot "tor-win-$ver.tar.gz"
        $urls = @(
            "https://dist.torproject.org/torbrowser/$ver/tor-expert-bundle-windows-x86_64-$ver.tar.gz",
            "https://archive.torproject.org/tor-package-archive/torbrowser/$ver/tor-expert-bundle-windows-x86_64-$ver.tar.gz"
        )
        foreach ($tarUrl in $urls) {
            if (Save-ValidatedFile $tarUrl $tarPath 5000000) {
                $torExt = Join-Path $tmpRoot ("tor-ext-" + [guid]::NewGuid().ToString("N"))
                New-Item -ItemType Directory -Force -Path $torExt | Out-Null
                tar -xzf $tarPath -C $torExt
                $torExe = Get-ChildItem -Path $torExt -Recurse -File -Filter "tor.exe" | Select-Object -First 1
                if ($torExe) {
                    Copy-Item $torExe.FullName $torPath -Force
                    Write-Host "Bundled tor.exe ($($torExe.Length) bytes) from Tor $ver"
                }
                $lyreExe = Get-ChildItem -Path $torExt -Recurse -File -Filter "lyrebird.exe" | Select-Object -First 1
                if ($lyreExe) {
                    Copy-Item $lyreExe.FullName $lyrePath -Force
                    Write-Host "Bundled lyrebird.exe ($($lyreExe.Length) bytes) from Tor $ver"
                }
                $dataDir = Join-Path $Stage "data"
                foreach ($geo in @("geoip", "geoip6")) {
                    $g = Get-ChildItem -Path $torExt -Recurse -File -Filter $geo | Select-Object -First 1
                    if ($g) {
                        New-Item -ItemType Directory -Force -Path $dataDir | Out-Null
                        Copy-Item $g.FullName (Join-Path $dataDir $geo) -Force
                    }
                }
                if ((Test-ValidBin $torPath 500000) -and (Test-ValidBin $lyrePath 500000)) {
                    $torDone = $true
                    break
                }
            }
        }
    }
    if (-not $torDone) {
        Write-Warning "Could not bundle Tor Expert Bundle (tor.exe / lyrebird.exe)"
    }
}

# 7. Standalone asrx-p2p sidecar (fallback Cargo build also runs in build-windows.yml)
$p2pPath = Join-Path $Stage "asrx-p2p.exe"
if (-not (Test-ValidBin $p2pPath 500000)) {
    if (-not (Save-ValidatedFile "https://github.com/sasha89sp/TorrServerUI/releases/download/asrx-p2p-latest/asrx-p2p-windows-x64.exe" $p2pPath 500000)) {
        Write-Warning "Prebuilt asrx-p2p.exe not yet available in release asrx-p2p-latest (workflow fallback will build it)"
    }
}

# 8. ffmpeg (static ffmpeg.exe for Smart TV audio transcoding, video preview frames, and yt-dlp)
$ffTarget = Join-Path $Stage "ffmpeg.exe"
if (-not (Test-ValidBin $ffTarget 5000000)) {
    $ffBundled = $false
    foreach ($url in @(
        "https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip",
        "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl.zip"
    )) {
        if ($ffBundled) { break }
        $ffDl = Join-Path $tmpRoot ("ffmpeg-" + [guid]::NewGuid().ToString("N") + ".zip")
        if (Save-ValidatedFile $url $ffDl 10000000) {
            $ffBundled = Extract-BinaryFromArchive $ffDl "ffmpeg.exe" $ffTarget 5000000
        }
    }
    if (-not $ffBundled) {
        try {
            $ffRel = Invoke-RestMethod -Uri "https://api.github.com/repos/BtbN/FFmpeg-Builds/releases/latest" -Headers $headers -TimeoutSec 30
            $ffAsset = $ffRel.assets | Where-Object { $_.name -match 'win64-gpl.*\.zip$' -and $_.name -notmatch 'shared' } | Select-Object -First 1
            if ($ffAsset) {
                $ffDl = Join-Path $tmpRoot "ffmpeg-btbn.zip"
                if (Save-ValidatedFile $ffAsset.browser_download_url $ffDl 10000000) {
                    $ffBundled = Extract-BinaryFromArchive $ffDl "ffmpeg.exe" $ffTarget 5000000
                }
            }
        } catch {
            Write-Warning "Querying BtbN FFmpeg release failed: $($_.Exception.Message)"
        }
    }
}

# 9. gallery-dl.exe (1800+ gallery & social media extractor for LibreGet; official host moved to Codeberg)
$gdlTarget = Join-Path $Stage "gallery-dl.exe"
if (-not (Test-ValidBin $gdlTarget 2000000)) {
    foreach ($api in @(
        "https://codeberg.org/api/v1/repos/mikf/gallery-dl/releases/latest",
        "https://api.github.com/repos/gdl-org/builds/releases/latest"
    )) {
        try {
            $rel = Invoke-RestMethod -Uri $api -Headers $headers -TimeoutSec 30
            $asset = $rel.assets | Where-Object {
                $_.name -eq "gallery-dl.exe" -or $_.name -eq "gallery-dl_windows.exe" -or $_.name -match '^gallery-dl.*win.*\.exe$'
            } | Select-Object -First 1
            if ($asset -and $asset.browser_download_url) {
                if (Save-ValidatedFile $asset.browser_download_url $gdlTarget 2000000) {
                    break
                }
            }
        } catch {
            Write-Warning "gallery-dl API lookup failed ($api): $($_.Exception.Message)"
        }
    }
}

Remove-Item $tmpRoot -Recurse -Force -ErrorAction SilentlyContinue
Write-Host "Windows sidecar staging contents:"
Get-ChildItem -Path $Stage | Select-Object Name, Length | Format-Table -AutoSize
