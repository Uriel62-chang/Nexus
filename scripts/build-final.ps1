$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$releaseExe = Join-Path $root 'src-tauri\target\release\nexus.exe'
$finalDir = Join-Path $root 'src-tauri\target\final-build\release'
$finalExe = Join-Path $finalDir 'nexus.exe'

Push-Location $root
try {
    & npx.cmd tauri build --no-bundle
    if ($LASTEXITCODE -ne 0) { throw "tauri build failed with exit code $LASTEXITCODE" }
    if (-not (Test-Path $releaseExe)) { throw "release executable was not produced: $releaseExe" }

    New-Item -ItemType Directory -Force -Path $finalDir | Out-Null
    Copy-Item $releaseExe $finalExe -Force

    $sourceHash = (Get-FileHash $releaseExe -Algorithm SHA256).Hash
    $finalHash = (Get-FileHash $finalExe -Algorithm SHA256).Hash
    if ($sourceHash -ne $finalHash) { throw "final executable hash does not match the release build" }

    $final = Get-Item $finalExe
    Write-Host ""
    Write-Host "Final launch path: $finalExe"
    Write-Host "Size:             $($final.Length) bytes"
    Write-Host "Built:            $($final.LastWriteTime.ToString('yyyy-MM-dd HH:mm:ss'))"
    Write-Host "SHA-256:          $finalHash"

    # Keep exactly one launchable application executable. This also removes
    # copied executables under target/release/build/*/out and old debug/test
    # artifacts; review-backups are intentionally preserved.
    & (Join-Path $PSScriptRoot 'clean-app-exes.ps1')
}
finally {
    Pop-Location
}
