# Rebuild the two embedded landing documents with the pinned Exact web renderer.
param([string]$ExactRoot = (Join-Path $PSScriptRoot '../../../exact-toolchain'))
$ErrorActionPreference = 'Stop'
$project = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$root = (Resolve-Path $ExactRoot).Path
$rev = git -C $root rev-parse HEAD
if ($rev -ne '6684510f00639c0dca3ff64871ca51b7f718bff8') { throw "Use the pinned Exact checkout from the README." }
$driver = Join-Path $root 'web/src/bin/unibridge_web.rs'
$source = Join-Path $PSScriptRoot 'build_web.rs'
if (Test-Path $driver) {
    if ((Get-FileHash $driver).Hash -ne (Get-FileHash $source).Hash) { throw "Driver path already in use." }
} else {
    New-Item -ItemType Directory -Force (Split-Path $driver) | Out-Null
    Copy-Item -LiteralPath $source -Destination $driver
}
$old = $env:CARGO_PROFILE_DEV_DEBUG
Push-Location $root
try {
    $env:CARGO_PROFILE_DEV_DEBUG = '0'
    foreach ($lang in 'en','zh') {
        $app = Join-Path $project "exact/$lang"
        $destination = Join-Path $project "src/web/$lang.html"
        cargo run --quiet --locked -p exact-static-web --bin unibridge_web -- $app $destination
        if ($LASTEXITCODE -ne 0) { throw "Exact failed for $lang." }
        Write-Output "Built $lang"
    }
} finally {
    Pop-Location
    $env:CARGO_PROFILE_DEV_DEBUG = $old
}