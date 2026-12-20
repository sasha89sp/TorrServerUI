param(
    [string]$Stage = "dist-win-x64"
)

$ErrorActionPreference = "Continue"
$ProgressPreference = "SilentlyContinue"
New-Item -ItemType Directory -Force -Path $Stage | Out-Null
$headers = @{ "User-Agent" = "AsrX-CI/1.0" }
$tmpRoot = Join-Path $env:TEMP ("asrx-sidecars-" + [guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Force -Path $tmpRoot | Out-Null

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

function Bundle-FromZipOrExe([string]$Repo, [string]$Pattern, [string]$ExeName, [string]$OutName, [int]$MinBytes = 100000) {
    try {
        $rel = Invoke-RestMethod -Uri "https://api.github.com/repos/$Repo/releases/latest" -Headers $headers -TimeoutSec 30
        $asset = $rel.assets | Where-Object { $_.name -match $Pattern } | Select-Object -First 1
        if (-not $asset) {
            Write-Warning "No asset matching '$Pattern' in $Repo"
            return $false
        }
        $dl = Join-Path $tmpRoot $asset.name
        if (-not (Save-ValidatedFile $asset.browser_download_url $dl $MinBytes)) {
            return $false
        }
        if ($asset.name -match '\.zip$') {
            $ext = Join-Path $tmpRoot ("zip-" + [guid]::NewGuid().ToString("N"))
            Expand-Archive -Path $dl -DestinationPath $ext -Force
            $found = Get-ChildItem -Path $ext -Recurse -File -Filter $ExeName | Select-Object -First 1
            if ($found) {
                Copy-Item $found.FullName (Join-Path $Stage $OutName) -Force
                Write-Host "Extracted $OutName ($($found.Length) bytes) from $($asset.name)"
                return $true
            }
            Write-Warning "$ExeName not found inside $($asset.name)"
            return $false
        } elseif ($asset.name -match '\.(tar\.gz|tgz)$') {
            $ext = Join-Path $tmpRoot ("tgz-" + [guid]::NewGuid().ToString("N"))
            New-Item -ItemType Directory -Force -Path $ext | Out-Null
            tar -xzf $dl -C $ext
            $found = Get-ChildItem -Path $ext -Recurse -File -Filter $ExeName | Select-Object -First 1
            if ($found) {
                Copy-Item $found.FullName (Join-Path $Stage $OutName) -Force
                Write-Host "Extracted $OutName ($($found.Length) bytes) from $($asset.name)"
                return $true
            }
            Write-Warning "$ExeName not found inside $($asset.name)"
            return $false
        } else {
            Copy-Item $dl (Join-Path $Stage $OutName) -Force
            return $true
        }
    } catch {
        Write-Warning "Skipping $OutName from $Repo`: $($_.Exception.Message)"
        return $false
    }
}

# 1. MatriX (TorrServer)
Save-ValidatedFile "https://github.com/YouROK/TorrServer/releases/latest/download/TorrServer-windows-amd64.exe" (Join-Path $Stage "TorrServer-windows-amd64.exe") 5000000 | Out-Null

# 2. aria2c
Bundle-FromZipOrExe "aria2/aria2" "win-64bit.*\.zip$" "aria2c.exe" "aria2c.exe" 500000 | Out-Null

# 3. rqbit
if (-not (Bundle-FromZipOrExe "ikatson/rqbit" "(windows|win).*(x86_64|amd64|x64).*\.(zip|exe|tar\.gz)$" "rqbit.exe" "rqbit.exe" 1000000)) {
    Bundle-FromZipOrExe "ikatson/rqbit" "x86_64-pc-windows.*\.(zip|exe|tar\.gz)$" "rqbit.exe" "rqbit.exe" 1000000 | Out-Null
}

# 4. AmneziaWG / wireproxy
if (-not (Bundle-FromZipOrExe "bropines/awg-wireproxy" "windows.*(amd64|x86_64|x64).*\.(zip|tar\.gz|exe)$" "*wireproxy*.exe" "wireproxy.exe" 500000)) {
    Bundle-FromZipOrExe "windtf/wireproxy" "windows.*(amd64|x86_64|x64).*\.(zip|tar\.gz|exe)$" "*wireproxy*.exe" "wireproxy.exe" 500000 | Out-Null
}

# 5. yt-dlp
Save-ValidatedFile "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe" (Join-Path $Stage "yt-dlp.exe") 2000000 | Out-Null

# 6. Tor Expert Bundle (tor.exe + lyrebird.exe + geoip)
try {
    $idx = (Invoke-WebRequest -Uri "https://dist.torproject.org/torbrowser/" -Headers $headers -TimeoutSec 30).Content
    $vers = [regex]::Matches($idx, 'href="(\d+\.\d+(?:\.\d+)?)/"') | ForEach-Object { $_.Groups[1].Value } | Sort-Object { [version]$_ } -Descending | Select-Object -Unique
    $ver = $vers | Select-Object -First 1
    if ($ver) {
        $tarUrl = "https://dist.torproject.org/torbrowser/$ver/tor-expert-bundle-windows-x86_64-$ver.tar.gz"
        $tarPath = Join-Path $tmpRoot "tor-win.tar.gz"
        if (Save-ValidatedFile $tarUrl $tarPath 5000000) {
            $torExt = Join-Path $tmpRoot "tor-ext"
            New-Item -ItemType Directory -Force -Path $torExt | Out-Null
            tar -xzf $tarPath -C $torExt
            $torExe = Get-ChildItem -Path $torExt -Recurse -File -Filter "tor.exe" | Select-Object -First 1
            if ($torExe) {
                Copy-Item $torExe.FullName (Join-Path $Stage "tor.exe") -Force
                Write-Host "Bundled tor.exe ($($torExe.Length) bytes) from Tor $ver"
            }
            $lyreExe = Get-ChildItem -Path $torExt -Recurse -File -Filter "lyrebird.exe" | Select-Object -First 1
            if ($lyreExe) {
                Copy-Item $lyreExe.FullName (Join-Path $Stage "lyrebird.exe") -Force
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
        }
    }
} catch {
    Write-Warning "Skipping Tor Expert Bundle bundling: $($_.Exception.Message)"
}

# 7. Standalone asrx-p2p sidecar (rebuilt only when crates/asrx-p2p/** changes)
if (-not (Save-ValidatedFile "https://github.com/sasha89sp/TorrServerUI/releases/download/asrx-p2p-latest/asrx-p2p-windows-x64.exe" (Join-Path $Stage "asrx-p2p.exe") 500000)) {
    Write-Warning "Prebuilt asrx-p2p.exe not yet available in release asrx-p2p-latest (run build-asrx-p2p.yml once)"
}

Remove-Item $tmpRoot -Recurse -Force -ErrorAction SilentlyContinue
Write-Host "Windows sidecar staging contents:"
Get-ChildItem -Path $Stage | Select-Object Name, Length | Format-Table -AutoSize
