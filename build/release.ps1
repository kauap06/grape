[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$Installer,
    [string]$Version = "",
    [string]$Tag = "",
    [string]$OutputDir = "",
    [string]$PrivateKeyPath = "",
    [string]$NotesUrl = ""
)

$ErrorActionPreference = "Stop"
$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$root = Split-Path -Parent $scriptDir
$installerPath = [System.IO.Path]::GetFullPath($Installer)
if (-not (Test-Path -LiteralPath $installerPath)) { throw "Instalador não encontrado: $installerPath" }

if ([string]::IsNullOrWhiteSpace($Version)) {
    $versionPath = Join-Path $root "VERSION"
    if (-not (Test-Path -LiteralPath $versionPath)) { throw "VERSION não encontrado: $versionPath" }
    $Version = (Get-Content -LiteralPath $versionPath -Raw).Trim()
}
if ($Version -notmatch '^\d+\.\d+\.\d+$') { throw "Versão inválida: $Version" }
if ([string]::IsNullOrWhiteSpace($Tag)) {
    # A versão 1.1.0 usa a tag curta v1.1; versões com patch usam a tag completa.
    if ($Version -match '^(\d+\.\d+)\.0$') { $Tag = "v$($Matches[1])" }
    else { $Tag = "v$Version" }
}
$Tag = $Tag.Trim()
if ($Tag -notmatch '^v?\d+(\.\d+){1,2}$') { throw "Tag inválida: $Tag" }
$tagVersion = $Tag
if (-not $tagVersion.StartsWith('v')) { $tagVersion = "v$tagVersion" }
$shortTag = "v" + ($Version -replace '\.0$', '')
if ($tagVersion -ne "v$Version" -and $tagVersion -ne $shortTag) {
    throw "A tag $Tag não corresponde à versão $Version (use v$Version, $shortTag ou a forma sem o prefixo v)."
}
$asset = "GrapeSetup-$Version.exe"
if ((Split-Path -Leaf $installerPath) -ne $asset) { throw "O instalador deve se chamar $asset (recebido: $(Split-Path -Leaf $installerPath))" }

if ([string]::IsNullOrWhiteSpace($OutputDir)) {
    $OutputDir = Join-Path $root "dist\release-$Version"
}
$OutputDir = [System.IO.Path]::GetFullPath($OutputDir)
New-Item -ItemType Directory -Force -Path $OutputDir | Out-Null

if ([string]::IsNullOrWhiteSpace($PrivateKeyPath)) {
    $PrivateKeyPath = Join-Path $env:USERPROFILE '.grape-update\private-key.xml'
}
$PrivateKeyPath = [System.IO.Path]::GetFullPath($PrivateKeyPath)
if (-not (Test-Path -LiteralPath $PrivateKeyPath)) { throw "Chave privada de assinatura não encontrada: $PrivateKeyPath" }
if ([string]::IsNullOrWhiteSpace($NotesUrl)) {
    $NotesUrl = "https://github.com/kauap06/grape/releases/tag/$Tag"
}
if ($NotesUrl -notmatch '^https://github\.com/kauap06/grape/releases/') { throw "notesUrl inválida: $NotesUrl" }

$file = Get-Item -LiteralPath $installerPath
$hash = (Get-FileHash -LiteralPath $installerPath -Algorithm SHA256).Hash.ToLowerInvariant()
$url = "https://github.com/kauap06/grape/releases/download/$Tag/$asset"
$publishedAt = [DateTime]::UtcNow.ToString("o", [System.Globalization.CultureInfo]::InvariantCulture)
$manifest = [ordered]@{
    schema = 1
    app = "Grape"
    version = $Version
    tag = $Tag
    asset = $asset
    url = $url
    sha256 = $hash
    size = [long]$file.Length
    notesUrl = $NotesUrl
    publishedAt = $publishedAt
}
$json = $manifest | ConvertTo-Json -Depth 5
$jsonPath = Join-Path $OutputDir "latest.json"
$signaturePath = Join-Path $OutputDir "latest.json.sig"
$encoding = New-Object System.Text.UTF8Encoding($false)
$bytes = $encoding.GetBytes($json)
[System.IO.File]::WriteAllBytes($jsonPath, $bytes)

$rsa = New-Object System.Security.Cryptography.RSACryptoServiceProvider
$sha = [System.Security.Cryptography.SHA256]::Create()
try {
    $rsa.FromXmlString((Get-Content -LiteralPath $PrivateKeyPath -Raw))
    $signature = $rsa.SignData($bytes, $sha)
    [System.IO.File]::WriteAllText($signaturePath, [Convert]::ToBase64String($signature), $encoding)
    $publicKeyPath = Join-Path $scriptDir "update-public-key.xml"
    if (-not (Test-Path -LiteralPath $publicKeyPath)) { throw "Chave pública não encontrada: $publicKeyPath" }
    $verify = New-Object System.Security.Cryptography.RSACryptoServiceProvider
    $verifySha = [System.Security.Cryptography.SHA256]::Create()
    try {
        $verify.FromXmlString((Get-Content -LiteralPath $publicKeyPath -Raw))
        if (-not $verify.VerifyData($bytes, $verifySha, [Convert]::FromBase64String((Get-Content -LiteralPath $signaturePath -Raw)))) {
            throw "A assinatura gerada não pôde ser verificada com a chave pública."
        }
    } finally { $verify.Dispose(); $verifySha.Dispose() }
} finally { $rsa.Dispose(); $sha.Dispose() }

Write-Host ""
Write-Host "Manifesto de atualização gerado"
Write-Host ("  versão:     " + $Version)
Write-Host ("  tag:        " + $Tag)
Write-Host ("  asset:      " + $asset)
Write-Host ("  tamanho:    " + $file.Length + " bytes")
Write-Host ("  SHA256:     " + $hash)
Write-Host ("  manifesto:  " + $jsonPath)
Write-Host ("  assinatura: " + $signaturePath)
Write-Host ""
Write-Host "Publique os dois arquivos como assets da release, junto com o instalador."