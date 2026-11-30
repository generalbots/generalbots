# Installs PostgreSQL 16 on a GitHub Windows runner for the build (libpq) and
# the smoke test (a server on 5432, superuser postgres/postgres).
#
# The default Chocolatey feed is intermittently unreachable (504 Gateway
# Timeout). Each attempt uses another feed; when all fail the step fails here,
# instead of later on the runner's own PostgreSQL service, which the image
# ships disabled.

$ErrorActionPreference = 'Stop'
$feeds = @(
    'https://community.chocolatey.org/api/v2/',
    'https://www.myget.org/F/chocolatey/api/v2/',
    'https://community.chocolatey.org/api/v2/;https://www.myget.org/F/chocolatey/api/v2/'
)
for ($attempt = 1; $attempt -le $feeds.Count; $attempt++) {
    Write-Host "Installing postgresql16 (attempt $attempt of $($feeds.Count))"
    & choco install postgresql16 --no-progress --limit-output -y `
        --params '/Password:postgres' --source $feeds[$attempt - 1]
    if ($LASTEXITCODE -eq 0 -and (Get-Service -Name 'postgresql-x64-16' -ErrorAction SilentlyContinue)) {
        exit 0
    }
    Write-Host "::warning::postgresql16 install attempt $attempt failed with exit $LASTEXITCODE"
    if ($attempt -lt $feeds.Count) { Start-Sleep -Seconds 15 }
}
throw "Chocolatey could not install postgresql16 after $($feeds.Count) attempts"
