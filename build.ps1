$ErrorActionPreference = "Stop"
$root = $PSScriptRoot
$build = Join-Path $root "build"
$version = (Get-Content "$root\app\package.json" -Raw | ConvertFrom-Json).version
if (-not $env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR = Join-Path $build "target" }
$release = Join-Path $env:CARGO_TARGET_DIR "release"

function Invoke-Step([string]$folder, [scriptblock]$command) {
    Push-Location (Join-Path $root $folder)
    try {
        & $command
        if ($LASTEXITCODE -ne 0) { throw "Build failed in $folder" }
    } finally {
        Pop-Location
    }
}

function Build-Project([string]$name) {
    Invoke-Step $name { npm ci --no-audit --no-fund }
    Invoke-Step $name { npm run build }
    Invoke-Step "$name\src-tauri" { cargo build --release --features custom-protocol }
}

New-Item -ItemType Directory -Force $build | Out-Null
Build-Project "app"

$payload = Join-Path $build "payload.zip"
Compress-Archive -Force -DestinationPath $payload -Path "$release\snapclip.exe", "$root\installer\README.txt"
$env:SNAPCLIP_PAYLOAD_ZIP = $payload
Build-Project "installer"

$setup = Join-Path $build "SnapClip-$version-Setup.exe"
Copy-Item -Force "$release\snapclip-installer.exe" $setup
Write-Host "Built $setup"
