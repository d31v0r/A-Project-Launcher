param(
    [Parameter(Mandatory = $true)]
    [string]$DistributionPath,
    [string]$PrivateKeyPath = (Join-Path $HOME '.aproject\distribution-ed25519.private'),
    [string]$PublicKeyPath = (Join-Path $HOME '.aproject\distribution-ed25519.public'),
    [switch]$AllowMissingNews
)

$ErrorActionPreference = 'Stop'

# Resolve inputs before switching cwd — relative paths must stay relative to the caller.
$DistributionRoot = (Resolve-Path -LiteralPath $DistributionPath).Path
$PrivateKeyResolved = (Resolve-Path -LiteralPath $PrivateKeyPath -ErrorAction SilentlyContinue).Path
$PublicKeyResolved = (Resolve-Path -LiteralPath $PublicKeyPath -ErrorAction SilentlyContinue).Path
if ($PrivateKeyResolved) { $PrivateKeyPath = $PrivateKeyResolved }
if ($PublicKeyResolved) { $PublicKeyPath = $PublicKeyResolved }

Set-Location (Split-Path -Parent $PSScriptRoot)

if ($PrivateKeyResolved -and $PrivateKeyResolved.StartsWith($DistributionRoot, [System.StringComparison]::OrdinalIgnoreCase)) {
    throw 'The private key must be stored outside the Distribution repository.'
}
if (!(Test-Path -LiteralPath $PrivateKeyPath -PathType Leaf)) {
    throw "Private signing key not found: $PrivateKeyPath"
}
if (!(Test-Path -LiteralPath (Join-Path $DistributionRoot 'catalog\index.json') -PathType Leaf)) {
    throw "Catalog not found: $DistributionRoot\catalog\index.json"
}
if (!(Test-Path -LiteralPath (Join-Path $DistributionRoot 'manifests') -PathType Container)) {
    throw "Manifests folder not found: $DistributionRoot\manifests"
}
$NewsJson = Join-Path $DistributionRoot 'news\index.json'
if (!(Test-Path -LiteralPath $NewsJson -PathType Leaf) -and -not $AllowMissingNews) {
    throw "news\index.json is required for launcher 0.5.3+. Create and sign it, or pass -AllowMissingNews."
}

$Signer = Join-Path $PWD 'target\release\aproject-distribution-sign.exe'
if (!(Test-Path $Signer -PathType Leaf)) {
    cargo build --release --features distribution-tools --bin aproject-distribution-sign
    if ($LASTEXITCODE -ne 0) { throw 'Could not build the Distribution signing utility.' }
}

$JsonFiles = @((Join-Path $DistributionRoot 'catalog\index.json')) + @(
    Get-ChildItem (Join-Path $DistributionRoot 'manifests') -Filter '*.json' -File | ForEach-Object { $_.FullName }
)
if (Test-Path -LiteralPath $NewsJson -PathType Leaf) {
    $JsonFiles += $NewsJson
}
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
