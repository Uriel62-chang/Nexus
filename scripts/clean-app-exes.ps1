$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$target = Join-Path $root 'src-tauri\target'
$final = Join-Path $target 'final-build\release\nexus.exe'
$backup = Join-Path $target 'review-backups'
$finalFull = [IO.Path]::GetFullPath($final)
$backupFull = [IO.Path]::GetFullPath($backup).TrimEnd('\') + '\'

if (-not (Test-Path $final)) { throw "Final executable is missing: $final" }

$removed = @()
$exes = Get-ChildItem $target -Recurse -File -Include nexus.exe,nexus-test.exe -ErrorAction SilentlyContinue
foreach ($exe in $exes) {
    $full = [IO.Path]::GetFullPath($exe.FullName)
    if ($full -eq $finalFull) { continue }
    if ($full.StartsWith($backupFull, [StringComparison]::OrdinalIgnoreCase)) { continue }
    Remove-Item $full -Force
    $removed += $full
}

$remaining = Get-ChildItem $target -Recurse -File -Include nexus.exe,nexus-test.exe -ErrorAction SilentlyContinue |
    Where-Object { [IO.Path]::GetFullPath($_.FullName) -ne $finalFull -and -not ([IO.Path]::GetFullPath($_.FullName).StartsWith($backupFull, [StringComparison]::OrdinalIgnoreCase)) }
if ($remaining) {
    throw "Unapproved application executables remain: $($remaining.FullName -join '; ')"
}

foreach ($path in $removed) { Write-Host "Removed unapproved application executable: $path" }
if (-not $removed) { Write-Host "No unapproved application executables found." }
