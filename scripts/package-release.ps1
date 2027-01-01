# Run from the repository root. CI signs in a separate, protected job.
# Locally, pass a signed file from your approved signing service or specify
# the thumbprint of a code signing certificate in CurrentUser\My.
[CmdletBinding(DefaultParameterSetName='Signed')]
param(
    [Parameter(Mandatory)][string]$Binary,
    [Parameter(Mandatory, ParameterSetName='Signed')][string]$Publisher,
    [Parameter(Mandatory, ParameterSetName='TestPackage')][switch]$TestPackage,
    [Parameter(Mandatory, ParameterSetName='Portable')][switch]$PortableRelease,
    [Parameter(ParameterSetName='Signed')][string]$CertificateThumbprint,
    [string]$OutputDirectory,
    [Parameter(ParameterSetName='Signed')][switch]$VerifyOnly
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

function Assert-ReleaseSignature([string]$Path) {
    $signature = Get-AuthenticodeSignature -LiteralPath $Path
    if ($signature.Status -ne 'Valid' -or $signature.SignatureType -ne 'Authenticode') {
        throw "Expected a valid embedded Authenticode signature. Status: $($signature.Status)"
    }
    if ($null -eq $signature.SignerCertificate -or $null -eq $signature.TimeStamperCertificate) {
        throw 'Missing signing certificate or timestamp.'
    }
    $name = $signature.SignerCertificate.GetNameInfo(
        [System.Security.Cryptography.X509Certificates.X509NameType]::SimpleName, $false)
    if ($name -cne $Publisher) { throw 'Unexpected publisher. Check WINDOWS_PUBLISHER.' }
    if ($CertificateThumbprint -and $signature.SignerCertificate.Thumbprint -ne $CertificateThumbprint) {
        throw 'The signing certificate does not match the selected certificate.'
    }
}

if (-not $TestPackage -and -not $PortableRelease -and [string]::IsNullOrWhiteSpace($Publisher)) { throw 'A publisher name is required.' }
$source = Get-Item -LiteralPath $Binary
if ($source.PSIsContainer -or $source.Extension -ne '.exe') { throw 'Expected an EXE file.' }
if ($VerifyOnly) {
    Assert-ReleaseSignature $source.FullName
    Write-Output 'Verified publisher, embedded signature and timestamp.'
    return
}

# An unsigned preview requires an explicit switch and a local test version.
# The normal packaging path always verifies the publisher and timestamp.
$root = Split-Path -Parent $PSScriptRoot
$manifest = Get-Content -LiteralPath (Join-Path $root 'Cargo.toml') -Raw -Encoding UTF8
if ($manifest -notmatch '(?m)^version\s*=\s*"(\d+\.\d+\.\d+(?:-test\.\d+)?)"\s*$') {
    throw 'Expected a stable version or a numbered test version.'
}
$tag = "v$($Matches[1])"
$app = 'AILinkCheck'
$preview = $PSCmdlet.ParameterSetName -eq 'TestPackage'
$portable = $PSCmdlet.ParameterSetName -eq 'Portable'
if ($portable -and (-not $PortableRelease -or $tag -cne 'v1.0.1' -or $source.Name -ine 'ai-link-check.exe')) {
    throw 'The portable exception is limited to the v1.0.1 Cargo build.'
}
if ($preview) {
    if (-not $TestPackage -or $env:GITHUB_ACTIONS -eq 'true' -or $tag -notmatch '-test\.\d+$') {
        throw 'TestPackage is only available for local -test.N builds.'
    }
    if ($source.Name -ine 'ai-link-check.exe' -or (Get-AuthenticodeSignature -LiteralPath $source.FullName).Status -ne 'NotSigned') {
        throw 'Use the unsigned local Cargo build for a test package.'
    }
    $asset = "$app-$tag-unsigned-Windows-x64.zip"
} else {
    if ($env:GITHUB_ACTIONS -eq 'true' -and $env:GITHUB_REF_NAME -cne $tag) { throw 'Tag/version mismatch.' }
    $asset = "$app-$tag-Windows-x64.zip"
}

if (-not $OutputDirectory) {
    $subdir = if ($preview) { "$tag-unsigned" } else { $tag }
    $OutputDirectory = Join-Path $root "dist\$subdir"
}
if (Test-Path -LiteralPath $OutputDirectory) { throw 'Choose a new output directory. No files replaced.' }

$path = $source.FullName
if ($PSBoundParameters.ContainsKey('CertificateThumbprint')) {
    if ($CertificateThumbprint -notmatch '^[a-fA-F0-9]{40}$') { throw 'Invalid certificate thumbprint.' }
    if ((Get-AuthenticodeSignature -LiteralPath $path).Status -ne 'NotSigned') {
        throw 'For an already signed binary, omit CertificateThumbprint and verify its publisher.'
    }
    $tool = (Get-Command signtool.exe -CommandType Application -ErrorAction Stop | Select-Object -First 1).Source
    $folder = New-Item -Path $OutputDirectory -ItemType Directory
    $staging = New-Item -Path (Join-Path $folder.FullName 'signed') -ItemType Directory
    $path = Join-Path $staging.FullName "$app.exe"
    [IO.File]::Copy($source.FullName, $path, $false)
    & $tool sign /sha1 $CertificateThumbprint /fd SHA256 /tr http://timestamp.digicert.com /td SHA256 $path
    if ($LASTEXITCODE -ne 0) { throw 'SignTool failed. Do not distribute this directory.' }
}

# Keep the verified image open for reading until its bytes have been captured.
$reader = [IO.File]::OpenRead($path)
try {
    if ($portable) {
        if ((Get-AuthenticodeSignature -LiteralPath $path).Status -ne 'NotSigned') {
            throw 'Use the unmodified Cargo build for this version.'
        }
    } elseif (-not $preview) { Assert-ReleaseSignature $path }
    $image = [IO.File]::ReadAllBytes($path)
} finally { $reader.Dispose() }
if (($preview -or $portable) -and -not [Text.Encoding]::ASCII.GetString($image).Contains($tag.Substring(1))) {
    throw 'The executable does not contain the Cargo version. Rebuild before packaging.'
}

function Get-ContentDigest([byte[]]$Bytes) {
    $sha = [Security.Cryptography.SHA256]::Create()
    try { return [BitConverter]::ToString($sha.ComputeHash($Bytes)).Replace('-', '').ToLowerInvariant() }
    finally { $sha.Dispose() }
}

# Package exactly these four files. Never enumerate the build folder or user profile.
Add-Type -AssemblyName System.IO.Compression
$notes = [IO.File]::ReadAllText((Join-Path $PSScriptRoot 'portable-readme.txt'))
$label = if ($preview) { 'UNSIGNED TEST BUILD' } elseif ($portable) { 'Portable' } else { 'Signed Windows build' }
$notes = $notes.Replace('{{version}}', $tag).Replace('{{status}}', $label)
$files = [ordered]@{}
$files["$app.exe"] = $image
$files['README.txt'] = [Text.Encoding]::UTF8.GetBytes($notes.Replace("`r`n", "`n").Replace("`n", "`r`n"))
$files['LICENSE.txt'] = [IO.File]::ReadAllBytes((Join-Path $root 'LICENSE'))
$lines = foreach ($name in $files.Keys) { "$(Get-ContentDigest $files[$name])  $name" }
$files['SHA256SUMS.txt'] = [Text.Encoding]::ASCII.GetBytes(($lines -join "`r`n") + "`r`n")

$buffer = [IO.MemoryStream]::new()
try {
    $archive = [IO.Compression.ZipArchive]::new($buffer, [IO.Compression.ZipArchiveMode]::Create, $true)
    try {
        foreach ($name in $files.Keys) {
            $entry = $archive.CreateEntry("$app/$name", [IO.Compression.CompressionLevel]::Optimal)
            $stream = $entry.Open()
            try { $stream.Write($files[$name], 0, $files[$name].Length) }
            finally { $stream.Dispose() }
        }
    } finally { $archive.Dispose() }
    $zip = $buffer.ToArray()
} finally { $buffer.Dispose() }

if (-not $PSBoundParameters.ContainsKey('CertificateThumbprint')) {
    $folder = New-Item -Path $OutputDirectory -ItemType Directory
}
$zipPath = Join-Path $folder.FullName $asset
$file = [IO.File]::Open($zipPath, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write)
try { $file.Write($zip, 0, $zip.Length) }
finally { $file.Dispose() }
$digest = (Get-FileHash -LiteralPath $zipPath -Algorithm SHA256).Hash.ToLowerInvariant()
if ($digest -cne (Get-ContentDigest $zip)) { throw 'ZIP write verification failed.' }
Set-Content -LiteralPath (Join-Path $folder.FullName 'SHA256SUMS.txt') -Value "$digest  $asset" -Encoding ascii
Write-Output "Packaged $asset ($label)"
