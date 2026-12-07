param(
    [string]$BuildId = "main",
    [string]$MinecraftVersion = "1.20.1",
    [string]$ForgeVersion = "47.4.29",
    [int]$JavaMajor = 17
)

$ErrorActionPreference = "Stop"
$root = Join-Path $env:LOCALAPPDATA "A-Project Launcher"
$instance = Join-Path (Join-Path $root "instances") $BuildId
$minecraft = Join-Path $instance "minecraft"
$game = Join-Path $instance "game"
$forgeCoordinate = "$MinecraftVersion-$ForgeVersion"
$forgeVersionId = "$MinecraftVersion-forge-$ForgeVersion"
$javaRoot = Join-Path $root "runtime-java$JavaMajor"
$javaExe = Get-ChildItem -LiteralPath $javaRoot -Filter "java.exe" -File -Recurse -ErrorAction SilentlyContinue | Select-Object -First 1
$javaPath = if ($javaExe) { $javaExe.FullName } else { Join-Path $javaRoot "<java.exe not found>" }

$checks = @(
    [pscustomobject]@{ Name = "Java $JavaMajor"; Path = $javaPath },
    [pscustomobject]@{ Name = "Vanilla Minecraft JSON"; Path = (Join-Path $minecraft "versions\$MinecraftVersion\$MinecraftVersion.json") },
    [pscustomobject]@{ Name = "Forge launcher profile"; Path = (Join-Path $minecraft "versions\$forgeVersionId\$forgeVersionId.json") },
    [pscustomobject]@{ Name = "Forge installer JAR"; Path = (Join-Path $minecraft "versions\.installers\forge-$forgeCoordinate-installer.jar") },
    [pscustomobject]@{ Name = "Launcher profiles file"; Path = (Join-Path $minecraft "launcher_profiles.json") },
    [pscustomobject]@{ Name = "Game directory"; Path = $game },
    [pscustomobject]@{ Name = "Forge libraries directory"; Path = (Join-Path $minecraft "libraries") }
)

Write-Host "A-Project Launcher install diagnostics" -ForegroundColor Cyan
Write-Host "Build: $BuildId | Minecraft: $MinecraftVersion | Forge: $ForgeVersion"
Write-Host "Data: $root"
Write-Host ""

$failed = @()
foreach ($check in $checks) {
    $exists = Test-Path -LiteralPath $check.Path
    $label = if ($exists) { "OK" } else { "MISSING" }
    $color = if ($exists) { "Green" } else { "Red" }
    Write-Host ("[{0}] {1}" -f $label, $check.Name) -ForegroundColor $color
    if (-not $exists) {
        $failed += $check
        Write-Host ("       {0}" -f $check.Path) -ForegroundColor DarkGray
    }
}

Write-Host ""
$launcherLog = Join-Path $root "logs\forge-installer.log"
$forgeLog = Join-Path $root "logs\forge-installer-debug.log"
if (Test-Path -LiteralPath $launcherLog) { Write-Host "Launcher log: $launcherLog" }
if (Test-Path -LiteralPath $forgeLog) { Write-Host "Forge log:    $forgeLog" }

if ($failed.Count -gt 0) {
    Write-Host ""
    Write-Host "$($failed.Count) required item(s) are missing. Review the Forge installer logs." -ForegroundColor Yellow
    exit 1
}

Write-Host ""
Write-Host "All expected install files are present." -ForegroundColor Green
exit 0
