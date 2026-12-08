param(
    [Parameter(Mandatory = $true)]
    [string]$DistributionPath,
    [string]$PrivateKeyPath = (Join-Path $HOME '.aproject\distribution-ed25519.private'),
    [string]$PublicKeyPath = (Join-Path $HOME '.aproject\distribution-ed25519.public')
)

$ErrorActionPreference = 'Stop'
Set-Location (Split-Path -Parent $PSScriptRoot)

$DistributionRoot = (Resolve-Path $DistributionPath).Path
$PrivateKeyResolved = (Resolve-Path $PrivateKeyPath -ErrorAction SilentlyContinue).Path
if ($PrivateKeyResolved -and $PrivateKeyResolved.StartsWith($DistributionRoot, [System.StringComparison]::OrdinalIgnoreCase)) {
    throw 'The private key must be stored outside the Distribution repository.'
}
if (!(Test-Path $PrivateKeyPath -PathType Leaf)) {
    throw "Private signing key not found: $PrivateKeyPath"
}
if (!(Test-Path (Join-Path $DistributionRoot 'catalog\index.json') -PathType Leaf)) {
    throw "Catalog not found: $DistributionRoot\catalog\index.json"
}
if (!(Test-Path (Join-Path $DistributionRoot 'manifests') -PathType Container)) {
    throw "Manifests folder not found: $DistributionRoot\manifests"
}

$Signer = Join-Path $PWD 'target\release\aproject-distribution-sign.exe'
if (!(Test-Path $Signer -PathType Leaf)) {
    cargo build --release --features distribution-tools --bin aproject-distribution-sign
    if ($LASTEXITCODE -ne 0) { throw 'Could not build the Distribution signing utility.' }
}

$JsonFiles = @((Join-Path $DistributionRoot 'catalog\index.json')) + @(
    Get-ChildItem (Join-Path $DistributionRoot 'manifests') -Filter '*.json' -File | ForEach-Object { $_.FullName }
)
if ($JsonFiles.Count -lt 2) {
    throw 'At least catalog/index.json and one manifests/*.json file are required.'
}

foreach ($JsonFile in $JsonFiles) {
    Write-Host "Signing $JsonFile"
    & $Signer sign $PrivateKeyPath $JsonFile
    if ($LASTEXITCODE -ne 0) {
        throw "Failed to sign $JsonFile"
    }
    & $Signer verify $PublicKeyPath $JsonFile
    if ($LASTEXITCODE -ne 0) {
        throw "Signature verification failed for $JsonFile"
    }
}

Write-Host ''
Write-Host 'All JSON files have detached .sig files and passed local verification. Commit the JSON files and their matching .sig files together.' -ForegroundColor Green
Write-Host 'Do not add the private key to the Distribution repository.' -ForegroundColor Yellow
