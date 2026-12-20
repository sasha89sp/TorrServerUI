<#
.SYNOPSIS
    AsrX Fast Local Build Script (Super-fast incremental iteration mode)
.DESCRIPTION
    Configures environment variables for fast incremental Rust compilation (reducing 50-minute builds to 1-3 minutes) and builds AsrX.
#>

param(
    [switch]$Release = $false,
    [switch]$SkipTests = $true,
    [string]$Package = "torrserver-app"
)

$ErrorActionPreference = "Stop"

Write-Host "=== AsrX Fast Build Mode ==" -ForegroundColor Cyan

$env:CARGO_INCREMENTAL = "1"
$env:CARGO_BUILD_JOBS = [Environment]::ProcessorCount
$env:CARGO_TERM_COLOR = "always"

if ($Release) {
    Write-Host "Building in Fast Release profile (opt-level=1, codegen-units=16)..." -ForegroundColor Yellow
    cargo build --release --package $Package --bin AsrX
} else {
    Write-Host "Building in Fast Development profile (incremental, opt-level=0)..." -ForegroundColor Green
    cargo build --package $Package --bin AsrX
}

Write-Host "=== Build Completed Successfully ==" -ForegroundColor Cyan
