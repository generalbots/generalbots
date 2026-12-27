# General Bots Desktop Edition — Windows uninstall/repair cleanup (#4179).
#
# Removes only artifacts listed in desktop-artifacts.tsv for the requested
# scope, asks the shared host to restore a still-valid prior file handler, and
# deletes the General Bots menu group only when it is empty. Never deletes
# user documents, shared MIME definitions, unrelated shortcuts or a later user
# default selection (UserChoice is never read or written).
param(
  [ValidateSet("User", "Machine")]
  [string]$Scope = "User",
  [string]$InstallDir = $PSScriptRoot,
  [switch]$ArtifactsOnly,
  [switch]$Quiet,
  [switch]$Yes
)

$ErrorActionPreference = "Stop"
function Say([string]$message) { if (-not $Quiet) { Write-Host $message } }

$DataDir = if ($Scope -eq "Machine") {
  Join-Path $env:ProgramData "GeneralBots"
} else {
  Join-Path $env:LOCALAPPDATA "GeneralBots"
}
$ManifestPath = Join-Path $DataDir "desktop-artifacts.tsv"
$Programs = if ($Scope -eq "Machine") {
  [Environment]::GetFolderPath("CommonPrograms")
} else {
  [Environment]::GetFolderPath("Programs")
}
$GroupDir = Join-Path $Programs "General Bots"

if (-not $ArtifactsOnly -and -not $Yes) {
  $running = Get-Process -Name "generalbots" -ErrorAction SilentlyContinue
  if ($running) {
    $answer = Read-Host "General Bots is still running. Save your work and quit it first. Continue removing shortcuts and program files? [y/N]"
    if ($answer -notmatch "^(y|yes)$") {
      Write-Host "Cancelled. Open General Bots and use Quit before uninstalling."
      exit 1
    }
  }
}

$Exe = Join-Path $InstallDir "generalbots.exe"
if (-not $ArtifactsOnly -and (Test-Path $Exe)) {
  # Restore a still-valid prior handler only when General Bots is still the
  # default; later user choices are left untouched by the host cleanup.
  try { & $Exe --desktop-uninstall-clean | Out-Null } catch { }
}

function Remove-OwnedPath([string]$path) {
  if ([string]::IsNullOrWhiteSpace($path)) { return 0 }
  if ($path -match "^HK(LM|CU):\\") {
    if (Test-Path $path) {
      Remove-Item -Path $path -Recurse -Force -ErrorAction SilentlyContinue
      return 1
    }
    return 0
  }
  if (-not [System.IO.Path]::IsPathRooted($path)) { return 0 }
  if (Test-Path -LiteralPath $path) {
    $item = Get-Item -LiteralPath $path
    if ($item.PSIsContainer) {
      if (-not (Get-ChildItem -LiteralPath $path -Force | Select-Object -First 1)) {
        Remove-Item -LiteralPath $path -Force -ErrorAction SilentlyContinue
        return 1
      }
      return 0
    }
    Remove-Item -LiteralPath $path -Force -ErrorAction SilentlyContinue
    return 1
  }
  return 0
}

$removed = 0
$groupOwned = $false
$hadManifest = Test-Path $ManifestPath
if ($hadManifest) {
  $rows = Get-Content -LiteralPath $ManifestPath -Encoding UTF8 | Select-Object -Skip 1
  foreach ($line in $rows) {
    $parts = $line -split "`t"
    if ($parts.Length -lt 4) { continue }
    if ($parts[0] -ne $Scope) { continue }
    $stableId = $parts[1]
    $path = $parts[3]
    if ($stableId -eq "install-root" -and $ArtifactsOnly) { continue }
    if ($stableId -eq "menu-group" -or $path -eq $GroupDir) {
      $groupOwned = $true
      continue
    }
    $removed += Remove-OwnedPath $path
  }
  Remove-Item -LiteralPath $ManifestPath -Force -ErrorAction SilentlyContinue
}

if (-not $hadManifest) {
  # Deterministic owned cleanup for interrupted/legacy installs.
  $removed += Remove-OwnedPath (Join-Path $Programs "General Bots.lnk")
  if (Test-Path $GroupDir) {
    Get-ChildItem -LiteralPath $GroupDir -Filter "General Bots*.lnk" -ErrorAction SilentlyContinue |
      ForEach-Object { Remove-Item -LiteralPath $_.FullName -Force -ErrorAction SilentlyContinue; $removed += 1 }
    $groupOwned = $true
  }
  $desktopLink = Join-Path ([Environment]::GetFolderPath("Desktop")) "General Bots.lnk"
  $removed += Remove-OwnedPath $desktopLink
}

# Delete the group only when it is empty; unrelated shortcuts are preserved.
if (Test-Path $GroupDir) {
  if (-not (Get-ChildItem -LiteralPath $GroupDir -Force | Select-Object -First 1)) {
    Remove-Item -LiteralPath $GroupDir -Force -ErrorAction SilentlyContinue
    $removed += 1
  } elseif ($groupOwned) {
    Say "Kept the General Bots menu group because unrelated items remain in $GroupDir"
  }
}

# Remove our registered capabilities/progids even if a manifest was missing.
$assocManifest = Join-Path $env:APPDATA "GeneralBots\file-associations.json"
if (Test-Path -LiteralPath $assocManifest) {
  Remove-Item -LiteralPath $assocManifest -Force -ErrorAction SilentlyContinue
  $removed += 1
}
foreach ($root in @("HKCU:\Software\Classes", "HKLM:\Software\Classes")) {
  if (Test-Path $root) {
    $removed += Remove-OwnedPath (Join-Path $root "Applications\generalbots.exe")
    Get-ChildItem -LiteralPath $root -ErrorAction SilentlyContinue |
      Where-Object { $_.PSChildName -like "GeneralBots.*" } |
      ForEach-Object { Remove-OwnedPath $_.PSPath; $removed += 1 }
  }
}
foreach ($caps in @("HKCU:\Software\GeneralBots", "HKLM:\Software\GeneralBots")) {
  $removed += Remove-OwnedPath $caps
}
foreach ($registered in @("HKCU:\Software\RegisteredApplications", "HKLM:\Software\RegisteredApplications")) {
  if (Test-Path $registered) {
    Remove-ItemProperty -Path $registered -Name "GeneralBots" -ErrorAction SilentlyContinue | Out-Null
  }
}

# Remove only the owned state directory when empty.
if (-not $ArtifactsOnly) {
  $stack = Join-Path $DataDir "registration"
  if (Test-Path $stack) {
    if (-not (Get-ChildItem -LiteralPath $stack -Force | Select-Object -First 1)) {
      Remove-Item -LiteralPath $stack -Force -ErrorAction SilentlyContinue
    }
  }
  if (Test-Path $DataDir) {
    if (-not (Get-ChildItem -LiteralPath $DataDir -Force | Select-Object -First 1)) {
      Remove-Item -LiteralPath $DataDir -Force -ErrorAction SilentlyContinue
    }
  }
}

if ($ArtifactsOnly) {
  Say "Removed $removed owned Windows desktop artifact(s) before reinstall."
} else {
  Say "Removed General Bots shortcuts, Open With registrations and program entries ($removed owned item(s))."
  Say "User documents and later default-app choices were preserved."
  Say "If Windows Settings still lists General Bots under Open With, open Default Apps and pick another handler."
}
