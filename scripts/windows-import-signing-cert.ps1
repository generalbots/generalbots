#Requires -Version 5.1
<#
.SYNOPSIS
Imports the Windows Authenticode code-signing certificate for a release job.

.DESCRIPTION
Fails closed when the WINDOWS_CERT or WINDOWS_CERT_PASSWORD secrets are absent
or the PFX is not a currently valid Code Signing certificate with a private
key. The temporary PFX is removed immediately after import. Writes the Tauri
bundle.windows signing config (certificate thumbprint, SHA-256 digest and RFC
3161 timestamp URL) and exports the thumbprint/config path through GITHUB_ENV
so later steps sign and verify every published Windows artifact.
#>
[CmdletBinding()]
param(
    [string]$ConfigPath = '',
    [string]$TimestampUrl = 'https://timestamp.digicert.com',
    [string]$ThumbprintEnvName = 'WINDOWS_SIGN_CERT_THUMBPRINT',
    [string]$ConfigEnvName = 'WINDOWS_SIGN_CONF'
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

function Fail([string]$Message) {
    throw "windows-import-signing-cert: $Message"
}

$base64 = $env:WINDOWS_CERT
$passwordText = $env:WINDOWS_CERT_PASSWORD
if ([string]::IsNullOrWhiteSpace($base64)) {
    Fail 'WINDOWS_CERT secret is required; refusing to build an unsigned Windows release.'
}
if ([string]::IsNullOrWhiteSpace($passwordText)) {
    Fail 'WINDOWS_CERT_PASSWORD secret is required; refusing to build an unsigned Windows release.'
}
$TimestampUrl = $TimestampUrl.Trim()
if ([string]::IsNullOrWhiteSpace($TimestampUrl) -or -not ($TimestampUrl -match '^https://')) {
    Fail 'TimestampUrl must be an HTTPS RFC 3161 timestamp endpoint.'
}

$tempRoot = if ($env:RUNNER_TEMP) { $env:RUNNER_TEMP } else { [IO.Path]::GetTempPath() }
$pfx = Join-Path $tempRoot ("windows-signing-{0}.pfx" -f [Guid]::NewGuid().ToString('N'))
$bytes = $null
$imported = @()
try {
    try {
        $bytes = [Convert]::FromBase64String(($base64 -replace '\s', ''))
    } catch {
        Fail 'WINDOWS_CERT is not valid base64.'
    }
    if ($bytes.Length -eq 0) {
        Fail 'WINDOWS_CERT decoded to an empty PFX.'
    }
    [IO.File]::WriteAllBytes($pfx, $bytes)
    $securePassword = ConvertTo-SecureString $passwordText -AsPlainText -Force
    try {
        $imported = @(Import-PfxCertificate -FilePath $pfx -CertStoreLocation 'Cert:\CurrentUser\My' -Password $securePassword)
    } catch {
        Fail 'could not import WINDOWS_CERT as a PFX/P12 code-signing certificate.'
    }
} finally {
    if (Test-Path -LiteralPath $pfx) {
        Remove-Item -LiteralPath $pfx -Force
    }
    $bytes = $null
}

$codeSigningOid = '1.3.6.1.5.5.7.3.3'
$cert = $null
foreach ($candidate in $imported) {
    if (-not $candidate.HasPrivateKey) { continue }
    $eku = @($candidate.EnhancedKeyUsageList | ForEach-Object { $_.ObjectId })
    if ($eku -notcontains $codeSigningOid) { continue }
    $cert = $candidate
    break
}
if (-not $cert) {
    $withKey = @($imported | Where-Object { $_.HasPrivateKey })
    if ($withKey.Count -eq 0) {
        Fail 'the imported certificate has no private key in the PFX.'
    }
    Fail 'the imported certificate is not valid for Code Signing (EKU 1.3.6.1.5.5.7.3.3).'
}
$now = Get-Date
if ($cert.NotBefore -gt $now) {
    Fail ("the imported certificate is not valid yet (NotBefore {0:o})." -f $cert.NotBefore)
}
if ($cert.NotAfter -le $now) {
    Fail ("the imported certificate expired at {0:o}; rotate WINDOWS_CERT before releasing." -f $cert.NotAfter)
}
if ([string]::IsNullOrWhiteSpace($cert.Subject)) {
    Fail 'the imported certificate has an empty subject.'
}

if ($ConfigPath) {
    $parent = Split-Path -Parent $ConfigPath
    if ($parent -and -not (Test-Path -LiteralPath $parent)) {
        New-Item -ItemType Directory -Force -Path $parent | Out-Null
    }
    $config = @{ bundle = @{ windows = @{
        certificateThumbprint = $cert.Thumbprint
        digestAlgorithm = 'sha256'
        timestampUrl = $TimestampUrl
    } } } | ConvertTo-Json -Depth 5
    $resolved = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($ConfigPath)
    $utf8NoBom = New-Object System.Text.UTF8Encoding -ArgumentList $false
    [IO.File]::WriteAllText($resolved, ($config + [Environment]::NewLine), $utf8NoBom)
    if ($ConfigEnvName) {
        [Environment]::SetEnvironmentVariable($ConfigEnvName, $resolved, 'Process')
        if ($env:GITHUB_ENV) {
            Add-Content -LiteralPath $env:GITHUB_ENV -Value ("{0}={1}" -f $ConfigEnvName, $resolved) -Encoding utf8
        }
    }
}

if ($ThumbprintEnvName) {
    [Environment]::SetEnvironmentVariable($ThumbprintEnvName, $cert.Thumbprint, 'Process')
    if ($env:GITHUB_ENV) {
        Add-Content -LiteralPath $env:GITHUB_ENV -Value ("{0}={1}" -f $ThumbprintEnvName, $cert.Thumbprint) -Encoding utf8
    }
}

Write-Host ("code-signing certificate imported: subject={0} thumbprint={1} notAfter={2:yyyy-MM-dd} timestamp={3}" -f $cert.Subject, $cert.Thumbprint, $cert.NotAfter, $TimestampUrl)
