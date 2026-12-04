# Launches the isolated test program with an explicit data root.
#
# Preconditions checked before launch:
# - the executable hash matches BUILD.json from build-isolated-test.ps1
# - NEXUS_TEST_ROOT is an explicit directory, not known production app data
# - the application itself additionally requires its own marker or an empty root
#
# This script does not update the production executable or database.

[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [string]$Root
)

$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$artifactDir = Join-Path $repo 'src-tauri\target\test-isolation'
$manifestPath = Join-Path $artifactDir 'BUILD.json'
if (-not (Test-Path -LiteralPath $manifestPath -PathType Leaf)) {
    throw "Missing build manifest. Run scripts/build-isolated-test.ps1 first."
}
$manifest = Get-Content -LiteralPath $manifestPath -Raw | ConvertFrom-Json
$exe = [string]$manifest.executable
if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) {
    throw "Isolated test executable is missing: $exe"
}
$expectedHash = ([string]$manifest.sha256).ToLowerInvariant()
$actualHash = (Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash.ToLowerInvariant()
if ($actualHash -ne $expectedHash) {
    throw "Executable hash does not match BUILD.json; rebuild before launching."
}
if ([string]$manifest.identifier -ne 'app.nexus.test') {
    throw "BUILD.json does not describe the isolated test identifier."
}

$full = [IO.Path]::GetFullPath($Root)
if (-not (Test-Path -LiteralPath $full -PathType Container)) {
    throw "Test root does not exist. Run scripts/prepare-isolated-run.ps1 first: $full"
}
$forbidden = @()
if ($env:APPDATA) { $forbidden += (Join-Path $env:APPDATA 'app.nexus.local') }
if ($env:LOCALAPPDATA) {
    $forbidden += (Join-Path $env:LOCALAPPDATA 'app.nexus.local')
    $forbidden += (Join-Path (Join-Path $env:LOCALAPPDATA 'Programs') 'Nexus')
}
$formalAppDir = Join-Path $repo 'src-tauri\target\final-build\release'
$forbidden += $formalAppDir
foreach ($path in $forbidden) {
    $resolved = [IO.Path]::GetFullPath($path)
    if ($full.Equals($resolved, [StringComparison]::OrdinalIgnoreCase) -or
        $full.StartsWith($resolved + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase)) {
        throw "Refusing to use a known production path as the test root: $full"
    }
}

$env:NEXUS_FORMAL_APP_DIR = $formalAppDir
$formalConfig = Join-Path $formalAppDir 'storage-location.json'
if (Test-Path -LiteralPath $formalConfig -PathType Leaf) {
    try {
        $formalLocation = Get-Content -LiteralPath $formalConfig -Raw | ConvertFrom-Json
        if ($formalLocation.databasePath) {
            $env:NEXUS_FORMAL_DB_PATH = [string]$formalLocation.databasePath
        }
    }
    catch {
        Write-Warning "Could not parse the formal storage-location.json; the test app will still reject known production directories."
    }
}
$env:NEXUS_TEST_ROOT = $full
$launchDir = Join-Path $repo 'src-tauri\target\test-isolation-launches'
New-Item -ItemType Directory -Force -Path $launchDir | Out-Null
$stamp = (Get-Date).ToUniversalTime().ToString('yyyyMMdd-HHmmss')
$launchId = [guid]::NewGuid().ToString('N').Substring(0, 8)
$recordPath = Join-Path $launchDir "$stamp-$launchId.json"
$appData = [Environment]::GetFolderPath('ApplicationData')
$formalFiles = @(
    (Join-Path $formalAppDir 'nexus.exe'),
    (Join-Path $appData 'app.nexus.local\storage-location.json'),
    (Join-Path $appData 'app.nexus.local\.nexus-last-location.json'),
    $formalConfig
)
if ($env:NEXUS_FORMAL_DB_PATH) {
    $formalDbDir = Split-Path -Path $env:NEXUS_FORMAL_DB_PATH -Parent
    if (Test-Path -LiteralPath $formalDbDir -PathType Container) {
        $formalFiles += @(Get-ChildItem -LiteralPath $formalDbDir -File | ForEach-Object { $_.FullName })
    }
}
$formalBefore = @{}
foreach ($file in $formalFiles) {
    if (Test-Path -LiteralPath $file -PathType Leaf) {
        $formalBefore[$file] = (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash
    }
}
$record = [ordered]@{
    schema              = 1
    purpose             = 'Nexus isolated test launch'
    launchId            = $launchId
    root                = $full
    executable          = $exe
    sha256              = $actualHash
    startedAt           = (Get-Date).ToUniversalTime().ToString('o')
    processId           = $null
    exitedAt            = $null
    exitCode            = $null
    formalFiles         = @($formalBefore.Keys)
    formalHashesBefore  = $formalBefore
    formalMismatchCount = $null
    formalMismatches     = @()
}
$record | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath $recordPath -Encoding UTF8
Write-Output "Launching isolated test program: $exe"
Write-Output "Test root: $full"
Write-Output "Launch record: $recordPath"
$process = Start-Process -FilePath $exe -PassThru
$record.processId = $process.Id
$record | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath $recordPath -Encoding UTF8
$process.WaitForExit()
$record.exitedAt = (Get-Date).ToUniversalTime().ToString('o')
$record.exitCode = $process.ExitCode
$mismatches = @()
foreach ($file in $formalBefore.Keys) {
    $actual = (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash
    if ($actual -ne $formalBefore[$file]) { $mismatches += $file }
}
$record.formalMismatchCount = $mismatches.Count
$record.formalMismatches = @($mismatches)
$record | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath $recordPath -Encoding UTF8
Write-Output "Formal path mismatches: $($mismatches.Count)"
Write-Output "Exit code: $($process.ExitCode)"
if ($mismatches.Count -gt 0) { exit 2 }
exit $process.ExitCode
