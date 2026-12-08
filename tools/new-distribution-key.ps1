$ErrorActionPreference = 'Stop'
Set-Location (Split-Path -Parent $PSScriptRoot)

$KeyDirectory = Join-Path $HOME '.aproject'
$PrivateKeyPath = Join-Path $KeyDirectory 'distribution-ed25519.private'
$PublicKeyPath = Join-Path $KeyDirectory 'distribution-ed25519.public'

if ((Test-Path $PrivateKeyPath) -or (Test-Path $PublicKeyPath)) {
    throw "A key file already exists in $KeyDirectory. The key generator refuses to overwrite keys. Back up the existing pair or choose different paths deliberately."
}

cargo run --release --features distribution-tools --bin aproject-distribution-sign -- keygen $PrivateKeyPath $PublicKeyPath
if ($LASTEXITCODE -ne 0) {
    throw 'Failed to generate Distribution Ed25519 key pair.'
}

Write-Host ''
Write-Host 'Next: add the PUBLIC key value to GitHub Repository Variables as APROJECT_DISTRIBUTION_PUBLIC_KEY.' -ForegroundColor Green
Write-Host 'Keep distribution-ed25519.private outside all repositories. Do not send it to anyone.' -ForegroundColor Yellow
