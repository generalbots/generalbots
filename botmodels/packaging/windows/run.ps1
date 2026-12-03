# Start BotModels. Installs the virtual environment on first run.
#
# Binds loopback by default: exposing the API is an explicit opt-in
# (set BOTMODELS_HOST), and a remote bind is refused by the app unless a
# generated API key is present. The key is never stored in this repository:
# it comes from $env:API_KEY / $env:BOTMODELS_API_KEY or is generated once
# under %LOCALAPPDATA%\GeneralBots\botmodels-api-key.
$ErrorActionPreference = 'Stop'

$Root = $PSScriptRoot
Set-Location $Root
$VenvPython = Join-Path $Root '.venv\Scripts\python.exe'

if (-not (Test-Path $VenvPython)) {
    & (Join-Path $Root 'install.ps1')
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}

function New-BotModelsKey {
    $rng = [System.Security.Cryptography.RandomNumberGenerator]::Create()
    try {
        $bytes = New-Object byte[] 32
        $rng.GetBytes($bytes)
        return (-join ($bytes | ForEach-Object { $_.ToString('x2') }))
    }
    finally {
        $rng.Dispose()
    }
}

$ApiKey = $env:API_KEY
if (-not $ApiKey) { $ApiKey = $env:BOTMODELS_API_KEY }
$KeyDir = if ($env:LOCALAPPDATA) { Join-Path $env:LOCALAPPDATA 'GeneralBots' } else { $Root }
$KeyFile = Join-Path $KeyDir 'botmodels-api-key'
if (-not $ApiKey) {
    if (Test-Path $KeyFile) {
        $ApiKey = (Get-Content $KeyFile -Raw).Trim()
    }
    if (-not $ApiKey) {
        New-Item -ItemType Directory -Force -Path $KeyDir | Out-Null
        $ApiKey = New-BotModelsKey
        Set-Content -Path $KeyFile -Value $ApiKey -NoNewline
    }
}
if (-not $ApiKey) { throw 'Unable to obtain a BotModels API key' }
$env:API_KEY = $ApiKey

$BindHost = if ($env:BOTMODELS_HOST) { $env:BOTMODELS_HOST } else { '127.0.0.1' }
$Port = if ($env:BOTMODELS_PORT) { $env:BOTMODELS_PORT } else { '8085' }

Write-Host "BotModels key: pass the value in $KeyFile to botserver as botmodels-api-key"
& $VenvPython -m uvicorn src.main:app --host $BindHost --port $Port
exit $LASTEXITCODE
