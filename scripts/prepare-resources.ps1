$ErrorActionPreference = "Stop"

$projectRoot = Split-Path -Parent $PSScriptRoot
$resourcesRoot = Join-Path $projectRoot "src-tauri\resources"
$zapretDestination = Join-Path $resourcesRoot "zapret"
$tgwsDestination = Join-Path $resourcesRoot "tgws"
$prerequisitesDestination = Join-Path $resourcesRoot "prerequisites"

$zapretVersion = "2.0.0"
$tgwsVersion = "v1.12.0"
$zapretUrl = "https://github.com/Flowseal/zapret-discord-youtube/releases/download/$zapretVersion/zapret-discord-youtube-$zapretVersion.zip"
$zapretArchiveSha256 = "D684DD566FF286A4C4FC5615E06455058859F01E98142E2853468A9509AC3D70"
$zapretManifestPath = Join-Path $PSScriptRoot "zapret-$zapretVersion.sha256"
$vcRedistUrl = "https://aka.ms/vc14/vc_redist.x64.exe"
$zapretUserFiles = @(
  "lists\ipset-exclude-user.txt",
  "lists\list-general-user.txt",
  "lists\list-exclude-user.txt"
)
$zapretRequiredFiles = @(
  "bin\ACTIVE_DISCORD_UDP.bin",
  "bin\ACTIVE_GAME_UDP.bin",
  "bin\WinDivert.dll",
  "bin\WinDivert64.sys",
  "bin\cygwin1.dll",
  "bin\quic_initial_4pda_to.bin",
  "bin\quic_initial_5ka_ru.bin",
  "bin\quic_initial_lemana_pro.bin",
  "bin\quic_initial_rutube_ru.bin",
  "bin\quic_initial_steam_chat_com.bin",
  "bin\quic_initial_steamcommunity_com.bin",
  "bin\quic_initial_steamstatic_com.bin",
  "bin\quic_initial_tencent_com.bin",
  "bin\quic_initial_www_google_com.bin",
  "bin\quic_initial_www_google_com_2.bin",
  "bin\quic_initial_www_google_com_3.bin",
  "bin\stun.bin",
  "bin\stun2.bin",
  "bin\tls_clienthello_4pda_to.bin",
  "bin\tls_clienthello_5ka_ru.bin",
  "bin\tls_clienthello_awswaf_com.bin",
  "bin\tls_clienthello_max_ru.bin",
  "bin\tls_clienthello_sochi_park.bin",
  "bin\tls_clienthello_steam_chat_com.bin",
  "bin\tls_clienthello_steamstatic_com.bin",
  "bin\tls_clienthello_teamspeak_com.bin",
  "bin\tls_clienthello_www_google_com.bin",
  "bin\tls_clienthello_www_google_com_2.bin",
  "bin\tls_clienthello_www_google_com_3.bin",
  "bin\tls_clienthello_www_sferum_ru.bin",
  "bin\winws2.exe",
  "general (ALT).bat",
  "general (ALT10).bat",
  "general (ALT11).bat",
  "general (ALT12).bat",
  "general (ALT13).bat",
  "general (ALT14).bat",
  "general (ALT2).bat",
  "general (ALT3).bat",
  "general (ALT4).bat",
  "general (ALT5).bat",
  "general (ALT6).bat",
  "general (ALT7).bat",
  "general (ALT8).bat",
  "general (ALT9).bat",
  "general (EXP).bat",
  "general (FAKE TLS AUTO ALT).bat",
  "general (FAKE TLS AUTO ALT2).bat",
  "general (FAKE TLS AUTO ALT3).bat",
  "general (FAKE TLS AUTO ALT4).bat",
  "general (FAKE TLS AUTO).bat",
  "general (SIMPLE FAKE ALT).bat",
  "general (SIMPLE FAKE ALT2).bat",
  "general (SIMPLE FAKE).bat",
  "general.bat",
  "lists\ipset-all.txt",
  "lists\ipset-all.txt.backup",
  "lists\ipset-exclude.txt",
  "lists\list-exclude.txt",
  "lists\list-general.txt",
  "lists\list-google.txt",
  "lua\blobs.lua",
  "lua\quic-upgrade.lua",
  "lua\wssize-compensate.lua",
  "lua\wssize-retry.lua",
  "lua\zapret-antidpi.lua",
  "lua\zapret-lib.lua",
  "service.bat",
  "utils\check_updates.enabled",
  "utils\targets.txt",
  "utils\test zapret.ps1"
)

function Get-ReleaseFile([string]$url, [string]$output) {
  Write-Host "Downloading $url"
  & curl.exe --fail --location --retry 4 --retry-delay 2 --connect-timeout 30 --output $output $url
  if ($LASTEXITCODE -ne 0 -or !(Test-Path $output)) {
    throw "Download failed: $url"
  }
}

function Test-ZapretBundle([string]$root, [string]$version) {
  foreach ($relative in $script:zapretRequiredFiles) {
    if (!(Test-Path -LiteralPath (Join-Path $root $relative) -PathType Leaf)) {
      return $false
    }
  }

  if (!(Test-Path -LiteralPath $script:zapretManifestPath -PathType Leaf)) {
    throw "Missing Zapret integrity manifest: $script:zapretManifestPath"
  }
  $manifest = Get-Content -LiteralPath $script:zapretManifestPath
  if ($manifest.Count -ne $script:zapretRequiredFiles.Count) {
    throw "Zapret integrity manifest has an unexpected number of entries"
  }
  foreach ($line in $manifest) {
    if ($line -notmatch '^([0-9a-fA-F]{64})  (.+)$') {
      throw "Invalid Zapret integrity manifest line: $line"
    }
    $expectedHash = $Matches[1]
    $relative = $Matches[2].Replace("/", "\")
    $path = Join-Path $root $relative
    if (!(Test-Path -LiteralPath $path -PathType Leaf)) {
      return $false
    }
    $actualHash = (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash
    if ($actualHash -ne $expectedHash) {
      return $false
    }
  }

  $service = Join-Path $root "service.bat"
  $versionLine = Select-String -LiteralPath $service -Pattern '^set "LOCAL_VERSION=([^"]+)"$' |
    Select-Object -First 1
  return $null -ne $versionLine -and $versionLine.Matches[0].Groups[1].Value -eq $version
}

New-Item -ItemType Directory -Force $zapretDestination, $tgwsDestination, $prerequisitesDestination | Out-Null

if (!(Test-ZapretBundle $zapretDestination $zapretVersion)) {
  $tempRoot = Join-Path ([System.IO.Path]::GetTempPath()) ("fn-resources-" + [Guid]::NewGuid().ToString("N"))
  $archive = Join-Path $tempRoot "zapret.zip"
  $extracted = Join-Path $tempRoot "zapret"
  try {
    New-Item -ItemType Directory -Force $tempRoot, $extracted | Out-Null
    Get-ReleaseFile $zapretUrl $archive
    $archiveHash = (Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash
    if ($archiveHash -ne $zapretArchiveSha256) {
      throw "Zapret archive checksum mismatch: expected $zapretArchiveSha256, got $archiveHash"
    }
    Expand-Archive -LiteralPath $archive -DestinationPath $extracted -Force
    $winws = Get-ChildItem $extracted -Recurse -Filter "winws2.exe" -File | Select-Object -First 1
    if (!$winws) {
      throw "The Zapret archive does not contain winws2.exe"
    }
    $sourceRoot = if ($winws.Directory.Name -eq "bin") { $winws.Directory.Parent.FullName } else { $winws.Directory.FullName }

    # Replace only upstream-owned runtime paths. Project attribution files in
    # the resource root remain intact, while a stale release cannot turn into
    # a mixed-version bundle.
    foreach ($relative in @("bin", "lists", "utils", "lua")) {
      $target = Join-Path $zapretDestination $relative
      if (Test-Path -LiteralPath $target) {
        Remove-Item -LiteralPath $target -Recurse -Force
      }
    }
    Get-ChildItem -LiteralPath $zapretDestination -Filter "general*.bat" -File -ErrorAction SilentlyContinue |
      Remove-Item -Force
    $service = Join-Path $zapretDestination "service.bat"
    if (Test-Path -LiteralPath $service) {
      Remove-Item -LiteralPath $service -Force
    }

    Copy-Item -Path (Join-Path $sourceRoot "*") -Destination $zapretDestination -Recurse -Force
  }
  finally {
    if (Test-Path $tempRoot) {
      Remove-Item -LiteralPath $tempRoot -Recurse -Force
    }
  }
}

# User-owned lists are created and maintained in `%APPDATA%\FN\zapret`.
# Never bundle upstream placeholders that could overwrite real user data.
foreach ($relative in $zapretUserFiles) {
  $path = Join-Path $zapretDestination $relative
  if (Test-Path -LiteralPath $path -PathType Leaf) {
    Remove-Item -LiteralPath $path -Force
  }
}

if (!(Test-ZapretBundle $zapretDestination $zapretVersion)) {
  throw "Zapret $zapretVersion resources are incomplete or mixed with another release"
}
Set-Content -LiteralPath (Join-Path $zapretDestination ".fn-bundled-version") -Value $zapretVersion -NoNewline -Encoding Ascii

$checksumPath = Join-Path $zapretDestination "SHA256SUMS.txt"
$checksumLines = Get-ChildItem -LiteralPath $zapretDestination -File -Recurse -Force |
  Where-Object { $_.FullName -ne $checksumPath } |
  Sort-Object FullName |
  ForEach-Object {
    $relative = $_.FullName.Substring($zapretDestination.Length).TrimStart("\").Replace("\", "/")
    $hash = (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
    "$hash  ./$relative"
  }
[System.IO.File]::WriteAllLines($checksumPath, $checksumLines, [System.Text.Encoding]::ASCII)

$tgwsExe = Join-Path $tgwsDestination "TgWsProxy_headless.exe"
$tgwsStamp = Join-Path $tgwsDestination ".fn-bundled-version"
$cachedTgwsVersion = if (Test-Path -LiteralPath $tgwsStamp) { (Get-Content -Raw -LiteralPath $tgwsStamp).Trim() } else { "" }
if (!(Test-Path $tgwsExe) -or (Get-Item $tgwsExe).Length -lt 1MB -or $cachedTgwsVersion -ne $tgwsVersion.TrimStart("v")) {
  & (Join-Path $PSScriptRoot "build-tgws-headless.ps1") -OutputPath $tgwsExe
  if (!(Test-Path $tgwsExe) -or (Get-Item $tgwsExe).Length -lt 1MB) {
    throw "Headless TGWS build failed: $tgwsExe"
  }
  Set-Content -LiteralPath $tgwsStamp -Value ($tgwsVersion.TrimStart("v")) -NoNewline -Encoding Ascii
}

$vcRedist = Join-Path $prerequisitesDestination "VC_redist.x64.exe"
if (!(Test-Path $vcRedist) -or (Get-Item $vcRedist).Length -lt 10MB) {
  Get-ReleaseFile $vcRedistUrl $vcRedist
}
$signature = Get-AuthenticodeSignature -LiteralPath $vcRedist
if ($signature.Status -ne "Valid" -or $signature.SignerCertificate.Subject -notmatch "Microsoft Corporation") {
  throw "Visual C++ Redistributable has an invalid Microsoft signature"
}

Write-Host "Bundled Zapret $zapretVersion, TGWS $tgwsVersion and Microsoft VC++ Runtime"
