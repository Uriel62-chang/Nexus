# Builds the feature-gated, isolated desktop test program.
#
# This deliberately uses a separate Cargo target directory and copies the
# result to a stable test-artifact folder. The production executable and the
# production database are not touched. The build manifest records the exact
# executable hash so the launch script can refuse a stale or replaced binary.

[CmdletBinding()]
param()

$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$targetDir = Join-Path $repo 'src-tauri\target\test-isolation-target'
$artifactDir = Join-Path $repo 'src-tauri\target\test-isolation'
New-Item -ItemType Directory -Force -Path $targetDir, $artifactDir | Out-Null
$env:CARGO_TARGET_DIR = $targetDir

Push-Location $repo
try {
    & npx.cmd tauri build --debug --no-bundle --features test-isolation --config src-tauri/tauri.test.conf.json
    if ($LASTEXITCODE -ne 0) {
        throw "tauri build failed with exit code $LASTEXITCODE"
    }
}
finally {
    Pop-Location
}

$builtExe = Join-Path $targetDir 'debug\nexus.exe'
if (-not (Test-Path -LiteralPath $builtExe -PathType Leaf)) {
    throw "Test build did not produce $builtExe"
}
$exe = Join-Path $artifactDir 'nexus-test.exe'
Copy-Item -LiteralPath $builtExe -Destination $exe -Force
$hash = (Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash.ToLowerInvariant()
$manifest = [ordered]@{
    schema         = 1
    purpose        = 'Nexus isolated test program'
    builtAt        = (Get-Date).ToUniversalTime().ToString('o')
    executable     = $exe
    sha256         = $hash
    sourceExe      = $builtExe
    cargoTargetDir = $targetDir
    config         = 'src-tauri/tauri.test.conf.json'
    identifier     = 'app.nexus.test'
    productName    = 'Nexus Test'
    features       = @('test-isolation')
    debugBuild     = $true
}
$manifestPath = Join-Path $artifactDir 'BUILD.json'
$manifest | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath $manifestPath -Encoding UTF8
Write-Output "Isolated test program: $exe"
Write-Output "SHA-256: $hash"
Write-Output "Build manifest: $manifestPath"
