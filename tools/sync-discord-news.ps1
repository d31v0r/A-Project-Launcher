param(
    [Parameter(Mandatory = $true)]
    [string]$DistributionPath,
    [Parameter(Mandatory = $true)]
    [string]$ChannelId,
    [string]$BotToken = $env:DISCORD_BOT_TOKEN,
    [int]$Limit = 20,
    [string]$GuildId = '',
    [switch]$Sign,
    [string]$PrivateKeyPath = (Join-Path $HOME '.aproject\distribution-ed25519.private'),
    [string]$PublicKeyPath = (Join-Path $HOME '.aproject\distribution-ed25519.public')
)

$ErrorActionPreference = 'Stop'

if ([string]::IsNullOrWhiteSpace($BotToken)) {
    throw 'Задайте -BotToken или переменную окружения DISCORD_BOT_TOKEN. Токен бота нельзя встраивать в лаунчер.'
}
if ($Limit -lt 1 -or $Limit -gt 50) {
    throw 'Limit должен быть от 1 до 50.'
}

# Resolve caller-relative paths before switching to the launcher repo root.
$DistributionRoot = (Resolve-Path -LiteralPath $DistributionPath).Path
if (Test-Path -LiteralPath $PrivateKeyPath -PathType Leaf) {
    $PrivateKeyPath = (Resolve-Path -LiteralPath $PrivateKeyPath).Path
}
if (Test-Path -LiteralPath $PublicKeyPath -PathType Leaf) {
    $PublicKeyPath = (Resolve-Path -LiteralPath $PublicKeyPath).Path
}

Set-Location (Split-Path -Parent $PSScriptRoot)

$NewsDir = Join-Path $DistributionRoot 'news'
New-Item -ItemType Directory -Force -Path $NewsDir | Out-Null
$NewsJson = Join-Path $NewsDir 'index.json'

$Headers = @{
    Authorization = "Bot $BotToken"
    'User-Agent'  = 'A-Project-News-Sync (https://github.com/d31v0r/A-Project-Launcher)'
}

$Uri = "https://discord.com/api/v10/channels/$ChannelId/messages?limit=$Limit"
$Response = Invoke-RestMethod -Method Get -Uri $Uri -Headers $Headers

function Get-NewsTitle {
    param([string]$Content, [string]$Fallback)
    $Trimmed = ($Content -replace '\r', '').Trim()
    if ([string]::IsNullOrWhiteSpace($Trimmed)) { return $Fallback }
    $FirstLine = ($Trimmed -split "`n")[0].Trim()
    if ($FirstLine.Length -gt 160) { return $FirstLine.Substring(0, 157) + '...' }
    return $FirstLine
}

function Get-NewsBody {
    param([string]$Content)
    $Trimmed = ($Content -replace '\r', '').Trim()
    if ([string]::IsNullOrWhiteSpace($Trimmed)) { return 'Смотрите сообщение в Discord.' }
    if ($Trimmed.Length -gt 4000) { return $Trimmed.Substring(0, 3997) + '...' }
    return $Trimmed
}

function ConvertTo-NewsJson {
    param([System.Collections.IList]$Items)
    $Buffer = New-Object System.Text.StringBuilder
    [void]$Buffer.Append('{"schema_version":1,"source":"Discord","items":[')
    for ($Index = 0; $Index -lt $Items.Count; $Index++) {
        if ($Index -gt 0) { [void]$Buffer.Append(',') }
        $Entry = $Items[$Index]
        $Payload = [ordered]@{
            id           = $Entry.id
            title        = $Entry.title
            body         = $Entry.body
            author       = $Entry.author
            published_at = $Entry.published_at
            url          = $Entry.url
        }
        $EntryJson = ($Payload | ConvertTo-Json -Compress -Depth 5)
        [void]$Buffer.Append($EntryJson)
    }
    [void]$Buffer.Append(']}')
    return $Buffer.ToString()
}

$Items = New-Object System.Collections.Generic.List[object]
foreach ($Message in @($Response)) {
    if ($Message.type -ne 0) { continue }
    $Content = [string]$Message.content
    if ([string]::IsNullOrWhiteSpace($Content) -and -not $Message.embeds) { continue }

    if ([string]::IsNullOrWhiteSpace($Content) -and $Message.embeds) {
        $Embed = @($Message.embeds)[0]
        $Parts = @()
        if ($Embed.title) { $Parts += [string]$Embed.title }
        if ($Embed.description) { $Parts += [string]$Embed.description }
        $Content = ($Parts -join "`n`n").Trim()
    }

    $AuthorName = if ($Message.author.global_name) {
        [string]$Message.author.global_name
    } elseif ($Message.author.username) {
        [string]$Message.author.username
    } else {
        'Discord'
    }
    if ($AuthorName.Length -gt 64) {
        $AuthorName = $AuthorName.Substring(0, 64)
    }

    $MessageUrl = $null
    if (-not [string]::IsNullOrWhiteSpace($GuildId)) {
        $MessageUrl = "https://discord.com/channels/$GuildId/$ChannelId/$($Message.id)"
    }

    $Items.Add([pscustomobject]@{
            id           = [string]$Message.id
            title        = Get-NewsTitle -Content $Content -Fallback 'Новость Discord'
            body         = Get-NewsBody -Content $Content
            author       = $AuthorName
            published_at = [string]$Message.timestamp
            url          = $MessageUrl
        }) | Out-Null
}

$JsonText = ConvertTo-NewsJson -Items $Items
[System.IO.File]::WriteAllText($NewsJson, $JsonText + "`n", [System.Text.UTF8Encoding]::new($false))
Write-Host "Записано $($Items.Count) новостей в $NewsJson"

if ($Sign) {
    & (Join-Path $PSScriptRoot 'sign-distribution.ps1') `
        -DistributionPath $DistributionRoot `
        -PrivateKeyPath $PrivateKeyPath `
        -PublicKeyPath $PublicKeyPath
}

Write-Host 'Коммитьте news/index.json вместе с news/index.json.sig после подписи.' -ForegroundColor Green
