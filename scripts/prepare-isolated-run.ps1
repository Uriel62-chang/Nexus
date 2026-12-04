# Creates an explicit, empty data root for an isolated desktop test run.
# The application writes its own non-empty marker into this directory on first
# start and refuses any root that is neither marked nor empty.

[CmdletBinding()]
param(
    [string]$Root
)

$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
if ([string]::IsNullOrWhiteSpace($Root)) {
    $stamp = (Get-Date).ToUniversalTime().ToString('yyyyMMdd-HHmmss')
    $suffix = [guid]::NewGuid().ToString('N').Substring(0, 8)
    $Root = Join-Path $repo "src-tauri\target\test-isolation-runs\$stamp-$suffix"
}
$full = [IO.Path]::GetFullPath($Root)
if (-not [IO.Path]::IsPathRooted($full)) {
    throw "Test root must be an absolute path: $Root"
}
$parent = Split-Path -Path $full -Parent
if ([string]::IsNullOrWhiteSpace($parent)) {
    throw "Test root must not be a drive root: $full"
}
New-Item -ItemType Directory -Force -Path $parent | Out-Null
if (Test-Path -LiteralPath $full) {
    if (-not (Test-Path -LiteralPath $full -PathType Container)) {
        throw "Test root exists and is not a directory: $full"
    }
    $entries = @(Get-ChildItem -LiteralPath $full -Force)
    if ($entries.Count -gt 0 -and -not (Test-Path -LiteralPath (Join-Path $full '.nexus-test-root.json'))) {
        throw "Test root is not empty and has no isolation marker: $full"
    }
}
else {
    New-Item -ItemType Directory -Path $full | Out-Null
}
Write-Output $full
