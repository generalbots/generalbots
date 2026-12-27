#Requires -Version 5.1
<#
.SYNOPSIS
Signs Windows artifacts with the imported Authenticode certificate and an
RFC 3161 timestamp, then verifies each signature immediately.

.DESCRIPTION
Uses signtool.exe with SHA-256 file digest (/fd SHA256), the imported
certificate thumbprint (/sha1), and an HTTPS RFC 3161 timestamp server
(/tr ... /td SHA256). Fails closed if a path is missing, signtool fails, the
signature status is not Valid, the signer does not match the expected
thumbprint, or the timestamp countersignature is absent.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string[]]$Paths,
    [string]$Thumbprint = '',
    [string]$TimestampUrl = 'https://timestamp.digicert.com'
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

if ([string]::IsNullOrWhiteSpace($Thumbprint)) {
    $Thumbprint = [Environment]::GetEnvironmentVariable('WINDOWS_SIGN_CERT_THUMBPRINT', 'Process')
}
if ([string]::IsNullOrWhiteSpace($Thumbprint)) {
    throw 'windows-sign-artifacts: WINDOWS_SIGN_CERT_THUMBPRINT is missing; certificate import did not run.'
}
$Thumbprint = ($Thumbprint -replace '\s', '').ToUpperInvariant()
$TimestampUrl = $TimestampUrl.Trim()
if ([string]::IsNullOrWhiteSpace($TimestampUrl) -or -not ($TimestampUrl -match '^https://')) {
    throw 'windows-sign-artifacts: TimestampUrl must be an HTTPS RFC 3161 timestamp endpoint.'
}

function Find-SignTool {
    $command = Get-Command signtool.exe -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($command) { return $command.Source }
    $roots = @()
    $pf86 = [Environment]::GetEnvironmentVariable('ProgramFiles(x86)')
    if ($pf86) { $roots += (Join-Path $pf86 'Windows Kits\10\bin') }
    $pf = [Environment]::GetEnvironmentVariable('ProgramFiles')
    if ($pf) { $roots += (Join-Path $pf 'Windows Kits\10\bin') }
    foreach ($root in $roots) {
        if (-not (Test-Path -LiteralPath $root)) { continue }
        $tool = Get-ChildItem -LiteralPath $root -Filter 'signtool.exe' -Recurse -File -ErrorAction SilentlyContinue |
            Where-Object { $_.FullName -match '\\x64\\' } |
            Sort-Object FullName -Descending |
            Select-Object -First 1
        if ($tool) { return $tool.FullName }
    }
    return $null
}

$signtool = Find-SignTool
if (-not $signtool) {
    throw 'windows-sign-artifacts: signtool.exe was not found in PATH or the Windows 10 SDK.'
}

foreach ($relative in $Paths) {
    $path = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($relative)
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) {
        throw "windows-sign-artifacts: $relative is missing; cannot sign a release artifact."
    }
    & $signtool sign /fd SHA256 /sha1 $Thumbprint /tr $TimestampUrl /td SHA256 $path | Out-Host
    if ($LASTEXITCODE -ne 0) {
        throw "windows-sign-artifacts: signtool failed for $relative (exit code $LASTEXITCODE)."
    }
    $signature = Get-AuthenticodeSignature -FilePath $path
    if ([string]$signature.Status -ne 'Valid') {
        throw "windows-sign-artifacts: $relative signature status is $($signature.Status): $($signature.StatusMessage)"
    }
    if (-not $signature.SignerCertificate) {
        throw "windows-sign-artifacts: $relative has no signer certificate."
    }
    if ($signature.SignerCertificate.Thumbprint.ToUpperInvariant() -ne $Thumbprint) {
        throw "windows-sign-artifacts: $relative was signed by unexpected certificate $($signature.SignerCertificate.Thumbprint)."
    }
    if (-not $signature.TimeStamperCertificate) {
        throw "windows-sign-artifacts: $relative has no RFC 3161 timestamp countersignature."
    }
    Write-Host ("signed and verified {0} (signer {1}, status {2})" -f $relative, $signature.SignerCertificate.Thumbprint, $signature.Status)
}
