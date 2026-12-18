$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Push-Location $root
try {
    cargo build --release
    $exe = Join-Path $root "target\release\keypet.exe"
    $dist = Join-Path $root "dist\KeyPet-win-x64"
    if (Test-Path $dist) { Remove-Item $dist -Recurse -Force }
    New-Item -ItemType Directory -Force -Path $dist | Out-Null
    Copy-Item $exe (Join-Path $dist "keypet.exe")
    Copy-Item (Join-Path $root "README.md") (Join-Path $dist "README.md")
    $zip = Join-Path $root "dist\KeyPet-win-x64.zip"
    if (Test-Path $zip) { Remove-Item $zip -Force }
    Compress-Archive -Path (Join-Path $dist "*") -DestinationPath $zip -CompressionLevel Optimal
    $exeSize = [math]::Round((Get-Item $exe).Length / 1MB, 2)
    $zipSize = [math]::Round((Get-Item $zip).Length / 1MB, 2)
    Write-Output "packaged: $zip"
    Write-Output "  exe: $exeSize MB"
    Write-Output "  zip: $zipSize MB"
}
finally {
    Pop-Location
}
