#Requires -Version 5.1
<#
.SYNOPSIS
Verifies every published Windows artifact with Get-AuthenticodeSignature and
writes per-artifact release evidence.

.DESCRIPTION
Checks that every requested file exists, reports Status = Valid, was signed by
the expected certificate thumbprint, and carries an RFC 3161 timestamp
countersignature. Writes a JSON evidence record with the SHA-256 and signature
fields for each artifact. Fails closed if any artifact does not verify.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string[]]$Paths,
    [string]$ExpectedThumbprint = '',
    [string]$EvidencePath = ''
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

if ([string]::IsNullOrWhiteSpace($ExpectedThumbprint)) {
    $ExpectedThumbprint = [Environment]::GetEnvironmentVariable('WINDOWS_SIGN_CERT_THUMBPRINT', 'Process')
}
if ([string]::IsNullOrWhiteSpace($ExpectedThumbprint)) {
    throw 'windows-verify-authenticode: WINDOWS_SIGN_CERT_THUMBPRINT is missing; cannot verify signer identity.'
}
$ExpectedThumbprint = ($ExpectedThumbprint -replace '\s', '').ToUpperInvariant()

$records = New-Object System.Collections.Generic.List[object]
$failures = New-Object System.Collections.Generic.List[string]

foreach ($relative in $Paths) {
    $path = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($relative)
    $name = [IO.Path]::GetFileName($path)
    $record = [ordered]@{
        artifact = $name
        path = ($relative -replace '\\', '/')
        sha256 = $null
        status = 'Missing'
        status_message = ''
        signer_subject = $null
        signer_thumbprint = $null
        signer_not_before = $null
        signer_not_after = $null
        timestamped = $false
        timestamp_authority_subject = $null
        timestamp_authority_not_after = $null
    }
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) {
        $failures.Add("$relative is missing")
        $records.Add([pscustomobject]$record)
        continue
    }
    $record.sha256 = (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant()
    $signature = Get-AuthenticodeSignature -FilePath $path
    $record.status = [string]$signature.Status
    $record.status_message = [string]$signature.StatusMessage
    if ($signature.SignerCertificate) {
        $record.signer_subject = [string]$signature.SignerCertificate.Subject
        $record.signer_thumbprint = ([string]$signature.SignerCertificate.Thumbprint).ToUpperInvariant()
        $record.signer_not_before = $signature.SignerCertificate.NotBefore.ToUniversalTime().ToString('o')
        $record.signer_not_after = $signature.SignerCertificate.NotAfter.ToUniversalTime().ToString('o')
    }
    if ($signature.TimeStamperCertificate) {
        $record.timestamped = $true
        $record.timestamp_authority_subject = [string]$signature.TimeStamperCertificate.Subject
        $record.timestamp_authority_not_after = $signature.TimeStamperCertificate.NotAfter.ToUniversalTime().ToString('o')
    }
    if ($record.status -ne 'Valid') {
        $failures.Add("$relative status $($record.status): $($record.status_message)")
    } elseif (-not $record.signer_thumbprint) {
        $failures.Add("$relative has no signer certificate")
    } elseif ($record.signer_thumbprint -ne $ExpectedThumbprint) {
        $failures.Add("$relative signer $($record.signer_thumbprint) does not match expected $ExpectedThumbprint")
    } elseif (-not $record.timestamped) {
        $failures.Add("$relative has no RFC 3161 timestamp countersignature")
    }
    $records.Add([pscustomobject]$record)
    Write-Host ("Authenticode {0}: status={1} signer={2} timestamped={3}" -f $relative, $record.status, $record.signer_thumbprint, $record.timestamped)
}

if ($EvidencePath) {
    $resolved = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($EvidencePath)
    $parent = Split-Path -Parent $resolved
    if ($parent -and -not (Test-Path -LiteralPath $parent)) {
        New-Item -ItemType Directory -Force -Path $parent | Out-Null
    }
    $evidence = [ordered]@{
        schema = 'generalbots.windows-authenticode-evidence/1'
        generated_utc = (Get-Date).ToUniversalTime().ToString('o')
        verification = 'Get-AuthenticodeSignature'
        repository = [Environment]::GetEnvironmentVariable('GITHUB_REPOSITORY', 'Process')
        commit = [Environment]::GetEnvironmentVariable('GITHUB_SHA', 'Process')
        run_id = [Environment]::GetEnvironmentVariable('GITHUB_RUN_ID', 'Process')
        run_attempt = [Environment]::GetEnvironmentVariable('GITHUB_RUN_ATTEMPT', 'Process')
        artifacts = $records.ToArray()
    }
    $json = $evidence | ConvertTo-Json -Depth 6
    $utf8NoBom = New-Object System.Text.UTF8Encoding -ArgumentList $false
    [IO.File]::WriteAllText($resolved, ($json + [Environment]::NewLine), $utf8NoBom)
    Write-Host "Authenticode evidence written to $EvidencePath"
}

if ($failures.Count -gt 0) {
    throw ("windows-verify-authenticode: verification failed for {0} artifact(s): {1}" -f $failures.Count, ($failures -join '; '))
}
Write-Host ("all {0} Windows artifact(s) are Authenticode Valid with RFC 3161 timestamps" -f $Paths.Count)
