# General Bots Desktop Edition — Windows shortcut / file-association setup (#4179).
#
# Registers the General Bots Start Menu group (one launcher + one shortcut per
# app in desktop-apps.tsv), one General Bots desktop shortcut, per-app icons
# with matching AppUserModelIDs, and scoped Open With ProgIDs/Capabilities.
# Never writes protected UserChoice values and never changes defaults; the
# Default Apps page is opened for explicit user consent.
#
# Usage:
#   powershell -NoProfile -ExecutionPolicy Bypass -File install-desktop.ps1 `
#     -InstallDir "C:\Program Files\General Bots" -Scope User -Version 7.1.2
param(
  [ValidateSet("User", "Machine")]
  [string]$Scope = "User",
  [string]$InstallDir = $PSScriptRoot,
  [string]$Version = "dev",
  [switch]$Repair,
  [switch]$NoDefaultApps
)

$ErrorActionPreference = "Stop"

if ($Scope -eq "User" -and $env:GB_ELEVATED_INSTALLER -eq "1") {
  throw "Refusing to create per-user shortcuts in the elevated installer profile. Run per-user registration as the target user or use -Scope Machine."
}

$AppDir = (Resolve-Path $InstallDir).Path
$Exe = Join-Path $AppDir "generalbots.exe"
$Catalog = Join-Path $AppDir "desktop-apps.tsv"
if (-not (Test-Path $Exe)) { throw "missing executable: $Exe" }
if (-not (Test-Path $Catalog)) { throw "missing app catalog: $Catalog" }

$DataDir = if ($Scope -eq "Machine") {
  Join-Path $env:ProgramData "GeneralBots"
} else {
  Join-Path $env:LOCALAPPDATA "GeneralBots"
}
New-Item -ItemType Directory -Force -Path $DataDir | Out-Null
$ManifestPath = Join-Path $DataDir "desktop-artifacts.tsv"
$RollbackPath = Join-Path $DataDir ("artifacts.rollback." + $PID + ".tsv")
$StateDir = Join-Path $DataDir "registration"
New-Item -ItemType Directory -Force -Path $StateDir | Out-Null

$Programs = if ($Scope -eq "Machine") {
  [Environment]::GetFolderPath("CommonPrograms")
} else {
  [Environment]::GetFolderPath("Programs")
}
$Desktop = [Environment]::GetFolderPath("Desktop")
$GroupDir = Join-Path $Programs "General Bots"
$DesktopShortcut = Join-Path $Desktop "General Bots.lnk"

function Escape-Tsv([string]$value) {
  return ($value -replace "`t", " " -replace "`r?`n", " ")
}

function Track([string]$stableId, [string]$path) {
  $line = @($Scope, $stableId, $Version, $path) -join "`t"
  Add-Content -LiteralPath $RollbackPath -Value $line -Encoding UTF8
}

function Write-Shortcut([string]$linkPath, [string]$target, [string]$arguments, [string]$icon, [string]$appId, [string]$description) {
  $shell = New-Object -ComObject WScript.Shell
  $shortcut = $shell.CreateShortcut($linkPath)
  $shortcut.TargetPath = $target
  $shortcut.Arguments = $arguments
  $shortcut.WorkingDirectory = $AppDir
  $shortcut.IconLocation = "$icon,0"
  $shortcut.Description = $description
  $shortcut.Save()
  if ($appId) {
    # AppUserModelID makes taskbar grouping, pinning and relaunch match the
    # per-app shortcut. The host sets the same per-window identity.
    $code = @"
using System;
using System.Runtime.InteropServices;
public static class GbShortcut {
  [ComImport, Guid("00021401-0000-0000-C000-000000000046")] class ShellLink {}
  [ComImport, InterfaceType(ComInterfaceType.InterfaceIsIUnknown), Guid("000214F9-0000-0000-C000-000000000046")]
  interface IShellLinkW {
    void GetPath([Out, MarshalAs(UnmanagedType.LPWStr)] System.Text.StringBuilder f, int c, IntPtr fdata, int flags);
    void GetIDList(out IntPtr pidl);
    void SetIDList(IntPtr pidl);
    void GetDescription([Out, MarshalAs(UnmanagedType.LPWStr)] System.Text.StringBuilder s, int c);
    void SetDescription([MarshalAs(UnmanagedType.LPWStr)] string s);
    void GetWorkingDirectory([Out, MarshalAs(UnmanagedType.LPWStr)] System.Text.StringBuilder s, int c);
    void SetWorkingDirectory([MarshalAs(UnmanagedType.LPWStr)] string s);
    void GetArguments([Out, MarshalAs(UnmanagedType.LPWStr)] System.Text.StringBuilder s, int c);
    void SetArguments([MarshalAs(UnmanagedType.LPWStr)] string s);
    void GetHotkey(out short h);
    void SetHotkey(short h);
    void GetShowCmd(out int s);
    void SetShowCmd(int s);
    void GetIconLocation([Out, MarshalAs(UnmanagedType.LPWStr)] System.Text.StringBuilder s, int c, out int i);
    void SetIconLocation([MarshalAs(UnmanagedType.LPWStr)] string s, int i);
    void SetRelativePath([MarshalAs(UnmanagedType.LPWStr)] string s, int r);
    void Resolve(IntPtr hwnd, int flags);
    void SetPath([MarshalAs(UnmanagedType.LPWStr)] string s);
  }
  [StructLayout(LayoutKind.Sequential, Pack = 4)] struct PropertyKey { public Guid fmtid; public uint pid; }
  [StructLayout(LayoutKind.Sequential, Pack = 4)] struct PropVariant { public ushort vt; public ushort r1, r2, r3; public IntPtr p; public int p2; }
  [ComImport, InterfaceType(ComInterfaceType.InterfaceIsIUnknown), Guid("886D8EEB-8CF2-4446-8D02-CDBA1DBDCF99")]
  interface IPropertyStore {
    void GetCount(out uint c);
    void GetAt(uint i, out PropertyKey k);
    void GetValue(ref PropertyKey k, out PropVariant v);
    void SetValue(ref PropertyKey k, ref PropVariant v);
    void Commit();
  }
  public static void SetAppId(string lnk, string appId) {
    var link = (IShellLinkW)new ShellLink();
    ((System.Runtime.InteropServices.ComTypes.IPersistFile)link).Load(lnk, 0);
    var store = (IPropertyStore)link;
    var key = new PropertyKey { fmtid = new Guid("9F4C2855-9F79-4B39-A8D0-E1D42DE1D5F3"), pid = 5 };
    var value = new PropVariant { vt = 31, p = Marshal.StringToCoTaskMemUni(appId) };
    store.SetValue(ref key, ref value);
    store.Commit();
    Marshal.FreeCoTaskMem(value.p);
  }
}
"@
    if (-not ("GbShortcut" -as [type])) { Add-Type -TypeDefinition $code }
    [GbShortcut]::SetAppId($linkPath, $appId)
    $streams = Get-Item -LiteralPath $linkPath -Stream * -ErrorAction SilentlyContinue
    if ($streams) { Unblock-File -LiteralPath $linkPath -ErrorAction SilentlyContinue }
  }
  Track ("shortcut-" + $appId.ToLowerInvariant()) $linkPath
}

function Set-RegValue([string]$key, [string]$name, [string]$value) {
  if (-not (Test-Path $key)) { New-Item -Path $key -Force | Out-Null }
  New-ItemProperty -Path $key -Name $name -Value $value -PropertyType String -Force | Out-Null
}

function Add-OpenWithProgId([string]$ext, [string]$progId) {
  $baseKey = if ($Scope -eq "Machine") { "HKLM:\Software\Classes" } else { "HKCU:\Software\Classes" }
  $openWith = Join-Path $baseKey ($ext + "\OpenWithProgids")
  if (-not (Test-Path $openWith)) { New-Item -Path $openWith -Force | Out-Null }
  New-ItemProperty -Path $openWith -Name $progId -Value "" -PropertyType String -Force | Out-Null
  Track ("openwith-" + $ext.TrimStart(".")) ($openWith + "\" + $progId)
}

function Remove-OwnedPath([string]$path) {
  if ([string]::IsNullOrWhiteSpace($path)) { return }
  if ($path -match "^HK(LM|CU):\\") {
    if (Test-Path $path) { Remove-Item -Path $path -Recurse -Force -ErrorAction SilentlyContinue }
    return
  }
  if (Test-Path -LiteralPath $path) {
    if ((Get-Item -LiteralPath $path).PSIsContainer) {
      if (-not (Get-ChildItem -LiteralPath $path -Force | Select-Object -First 1)) {
        Remove-Item -LiteralPath $path -Force -ErrorAction SilentlyContinue
      }
    } else {
      Remove-Item -LiteralPath $path -Force -ErrorAction SilentlyContinue
    }
  }
}

# Repeatable install/repair: remove our previously owned artifacts first so
# renamed/removed apps never leave stale shortcuts or duplicate entries.
$OldManifest = $ManifestPath
if ((Test-Path $OldManifest) -or -not $Repair) {
  if (Test-Path $OldManifest) {
    $Uninstaller = Join-Path $AppDir "uninstall-desktop.ps1"
    if (Test-Path $Uninstaller) {
      & powershell -NoProfile -ExecutionPolicy Bypass -File $Uninstaller -Scope $Scope -ArtifactsOnly -Quiet | Out-Null
    }
  }
}
$LegacyLauncher = Join-Path $Programs "General Bots.lnk"
if (Test-Path $LegacyLauncher) { Track "legacy-launcher" $LegacyLauncher }

New-Item -ItemType File -Force -Path $RollbackPath | Out-Null
$newPaths = New-Object System.Collections.Generic.List[string]
try {
  New-Item -ItemType Directory -Force -Path $GroupDir | Out-Null
  Track "menu-group" $GroupDir

  $LauncherIcon = Join-Path $AppDir "generalbots.ico"
  if (-not (Test-Path $LauncherIcon)) { throw "missing launcher icon: $LauncherIcon" }
  Write-Shortcut (Join-Path $GroupDir "General Bots.lnk") $Exe "--launcher" $LauncherIcon "org.generalbots.desktop.Launcher" "General Bots launcher"
  Write-Shortcut $DesktopShortcut $Exe "--launcher" $LauncherIcon "org.generalbots.desktop.Launcher" "Open the General Bots launcher"

  $seen = @{}
  foreach ($row in (Import-Csv -LiteralPath $Catalog -Delimiter "`t" -Encoding UTF8)) {
    $id = [string]$row.id
    if (-not $id -or $id -eq "id") { continue }
    if ($seen.ContainsKey($id)) { throw "duplicate desktop app id: $id" }
    $seen[$id] = $true
    if ($id -notmatch "^[a-z0-9][a-z0-9-]*$") { throw "unsafe app id: $id" }
    $AppIcon = Join-Path $AppDir ("icons\windows\general-bots-" + $id + ".ico")
    if (-not (Test-Path $AppIcon)) { throw "missing icon for app $id" }
    $link = Join-Path $GroupDir ("General Bots - " + ($row.title -replace '[\\/:*?"<>|]', '') + ".lnk")
    Write-Shortcut $link $Exe ("--app " + $id) $AppIcon ("org.generalbots.desktop.app." + $id) ("Open " + $row.title + " in General Bots")
  }

  # File associations: register Open With choices only, never the default.
  $baseKey = if ($Scope -eq "Machine") { "HKLM:\Software\Classes" } else { "HKCU:\Software\Classes" }
  $appsKey = Join-Path $baseKey "Applications\generalbots.exe"
  Set-RegValue (Join-Path $appsKey "shell\open\command") "(Default)" ("`"$Exe`" --open `"%1`"")
  Track "progid-application" $appsKey

  $capsRoot = if ($Scope -eq "Machine") { "HKLM:\Software\GeneralBots" } else { "HKCU:\Software\GeneralBots" }
  $capsKey = Join-Path $capsRoot "Capabilities"
  Set-RegValue $capsKey "ApplicationName" "General Bots"
  Set-RegValue $capsKey "ApplicationDescription" "Open office and image files in General Bots desktop apps"
  Set-RegValue (Join-Path $capsKey "FileAssociations") "(Default)" ""
  Track "capabilities" $capsRoot
  $registeredApps = if ($Scope -eq "Machine") { "HKLM:\Software\RegisteredApplications" } else { "HKCU:\Software\RegisteredApplications" }
  if (-not (Test-Path $registeredApps)) { New-Item -Path $registeredApps -Force | Out-Null }
  New-ItemProperty -Path $registeredApps -Name "GeneralBots" -Value "Software\GeneralBots\Capabilities" -PropertyType String -Force | Out-Null
  Track "registered-application" ($registeredApps + "\GeneralBots")

  $formatsPath = Join-Path $AppDir "desktop-file-formats.tsv"
  if (Test-Path $formatsPath) {
    foreach ($fmt in (Import-Csv -LiteralPath $formatsPath -Delimiter "`t" -Encoding UTF8)) {
      $ext = "." + ([string]$fmt.ext).TrimStart(".")
      if (-not $fmt.ext -or [string]$fmt.available -ne "true") { continue }
      $progId = "GeneralBots." + ([string]$fmt.ext)
      $progKey = Join-Path $baseKey $progId
      Set-RegValue (Join-Path $progKey "DefaultIcon") "(Default)" ("`"$Exe`",0")
      Set-RegValue (Join-Path $progKey "shell\open\command") "(Default)" ("`"$Exe`" --open `"%1`"")
      Set-RegValue (Join-Path $progKey "shell\open") "FriendlyAppName" "General Bots"
      Track ("progid-" + ([string]$fmt.ext)) $progKey
      Add-OpenWithProgId $ext $progId
      Set-RegValue (Join-Path $capsKey "FileAssociations") $ext $progId
    }
  }

  # Merge rollback entries into the persistent manifest.
  $lines = New-Object System.Collections.Generic.List[string]
  $lines.Add("scope`tstable_id`tversion`tpath")
  if (Test-Path $ManifestPath) {
    Get-Content -LiteralPath $ManifestPath -Encoding UTF8 | Select-Object -Skip 1 | ForEach-Object { $lines.Add($_) }
  }
  Get-Content -LiteralPath $RollbackPath -Encoding UTF8 | ForEach-Object {
    if ($_ -and $_ -notmatch "^scope`t") { $lines.Add($_) }
  }
  $tmp = $ManifestPath + ".tmp"
  [System.IO.File]::WriteAllLines($tmp, ($lines | Select-Object -Unique), (New-Object System.Text.UTF8Encoding($false)))
  Move-Item -LiteralPath $tmp -Destination $ManifestPath -Force
  Remove-Item -LiteralPath $RollbackPath -Force -ErrorAction SilentlyContinue

  if (-not $NoDefaultApps) {
    Start-Process "ms-settings:defaultapps?registeredAppUser=GeneralBots"
  }
  Write-Host "Registered General Bots shortcuts and Open With entries in $Scope scope ($($seen.Count) apps)."
  Write-Host "Desktop shortcut: $DesktopShortcut"
  Write-Host "Manifest: $ManifestPath"
} catch {
  $errorText = $_
  Write-Error "Registration failed: $errorText. Rolling back this registration pass."
  $removed = 0
  $remaining = 0
  if (Test-Path $RollbackPath) {
    Get-Content -LiteralPath $RollbackPath -Encoding UTF8 | ForEach-Object {
      $parts = $_ -split "`t"
      if ($parts.Length -ge 4) {
        try { Remove-OwnedPath $parts[3]; $removed += 1 } catch { $remaining += 1 }
      }
    }
    Remove-Item -LiteralPath $RollbackPath -Force -ErrorAction SilentlyContinue
  }
  if ((Test-Path $GroupDir) -and -not (Get-ChildItem -LiteralPath $GroupDir -Force | Select-Object -First 1)) {
    Remove-Item -LiteralPath $GroupDir -Force -ErrorAction SilentlyContinue
  }
  Write-Host "Rolled back $removed owned item(s); $remaining item(s) need manual cleanup."
  exit 1
}
