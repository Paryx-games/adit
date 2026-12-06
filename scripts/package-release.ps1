$ErrorActionPreference = 'Stop'
$version = $env:RELEASE_TAG -replace '^v', ''
$base = "adit-v$version-windows-x64"

foreach ($name in @('adit.exe', 'installer.exe')) {
  if (-not (Test-Path "release/$name")) {
    throw "$name was not found in the release directory."
  }
}

Move-Item -LiteralPath release/adit.exe -Destination "release/$base.exe"
Move-Item -LiteralPath release/installer.exe -Destination "release/$base-setup.exe"

Set-Content -LiteralPath release/COMMIT.txt -Value $env:RELEASE_SHA -Encoding ascii

$hashes = [ordered]@{}
foreach ($file in Get-ChildItem -Path release -File | Sort-Object Name) {
  $hashes[$file.Name] = (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash.ToLower()
}

$checksums = foreach ($name in $hashes.Keys) { "$($hashes[$name])  $name" }
Set-Content -Path release/SHA256SUMS.txt -Value $checksums
