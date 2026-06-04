[CmdletBinding()]
param(
    [string]$Version = "",
    [ValidateSet("debug", "release")]
    [string]$Configuration = "release",
    [string]$OutputRoot = "release",
    [switch]$NoZip
)

$ErrorActionPreference = "Stop"

$repoRoot = Split-Path -Parent $PSScriptRoot
$packageJsonPath = Join-Path $repoRoot "package.json"

if (-not $Version) {
    if ($env:GITHUB_REF_TYPE -eq "tag" -and $env:GITHUB_REF_NAME) {
        $Version = $env:GITHUB_REF_NAME
    } else {
        $packageJson = Get-Content -LiteralPath $packageJsonPath -Raw -Encoding utf8 | ConvertFrom-Json
        $Version = "v$($packageJson.version)"
    }
}

$safeVersion = $Version -replace "^refs/tags/", ""
$safeVersion = $safeVersion -replace "[^\w.\-]+", "-"
$packageName = "ListenPaper-$safeVersion-windows-portable"

$outputRootPath = [System.IO.Path]::GetFullPath((Join-Path $repoRoot $OutputRoot))
$packageDir = [System.IO.Path]::GetFullPath((Join-Path $outputRootPath $packageName))

if (-not $packageDir.StartsWith($outputRootPath, [System.StringComparison]::OrdinalIgnoreCase)) {
    throw "Package directory is outside output root: $packageDir"
}

$targetDir = Join-Path $repoRoot "src-tauri\target\$Configuration"
$exeSource = Join-Path $targetDir "listenpaper.exe"
$pdfiumSource = Join-Path $targetDir "pdfium.dll"

if (-not (Test-Path -LiteralPath $exeSource -PathType Leaf)) {
    throw "Missing executable. Build first: pnpm tauri build"
}

if (-not (Test-Path -LiteralPath $pdfiumSource -PathType Leaf)) {
    $pdfiumSource = Join-Path $repoRoot "lib\pdfium\bin\pdfium.dll"
}

if (-not (Test-Path -LiteralPath $pdfiumSource -PathType Leaf)) {
    throw "Missing pdfium.dll: $pdfiumSource"
}

New-Item -ItemType Directory -Force -Path $outputRootPath | Out-Null

if (Test-Path -LiteralPath $packageDir) {
    Remove-Item -LiteralPath $packageDir -Recurse -Force
}

New-Item -ItemType Directory -Force -Path $packageDir | Out-Null

Copy-Item -LiteralPath $exeSource -Destination (Join-Path $packageDir "ListenPaper.exe")
Copy-Item -LiteralPath $pdfiumSource -Destination (Join-Path $packageDir "pdfium.dll")
Copy-Item -LiteralPath (Join-Path $repoRoot "README.md") -Destination (Join-Path $packageDir "README.md")
Copy-Item -LiteralPath (Join-Path $repoRoot "LICENSE") -Destination (Join-Path $packageDir "LICENSE")
Copy-Item -LiteralPath (Join-Path $repoRoot "lib\pdfium\LICENSE") -Destination (Join-Path $packageDir "PDFIUM-LICENSE.txt")

$zipPath = Join-Path $outputRootPath "$packageName.zip"
$shaPath = "$zipPath.sha256"

if (-not $NoZip) {
    if (Test-Path -LiteralPath $zipPath) {
        Remove-Item -LiteralPath $zipPath -Force
    }

    Compress-Archive -LiteralPath $packageDir -DestinationPath $zipPath -Force

    $hash = (Get-FileHash -LiteralPath $zipPath -Algorithm SHA256).Hash
    Set-Content -LiteralPath $shaPath -Value "$hash  $(Split-Path -Leaf $zipPath)" -Encoding ascii
}

if ($env:GITHUB_OUTPUT) {
    "package_name=$packageName" | Out-File -FilePath $env:GITHUB_OUTPUT -Encoding utf8 -Append
    "package_dir=$packageDir" | Out-File -FilePath $env:GITHUB_OUTPUT -Encoding utf8 -Append
    "zip_path=$zipPath" | Out-File -FilePath $env:GITHUB_OUTPUT -Encoding utf8 -Append
    "sha256_path=$shaPath" | Out-File -FilePath $env:GITHUB_OUTPUT -Encoding utf8 -Append
}

Write-Host "Portable package directory: $packageDir"
if (-not $NoZip) {
    Write-Host "Portable package zip: $zipPath"
    Write-Host "SHA256 file: $shaPath"
}
