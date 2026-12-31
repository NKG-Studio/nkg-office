param([string]$OutputDirectory = (Join-Path $PSScriptRoot '../dist/nkg-office'))
$ErrorActionPreference = 'Stop'
if ($env:OS -ne 'Windows_NT') { throw 'Windows x64 is required.' }
Push-Location (Join-Path $PSScriptRoot '..')
try {
    $hostInfo = rustc -vV
    if ($hostInfo -notcontains 'host: x86_64-pc-windows-msvc') { throw 'Use the Windows x64 MSVC toolchain.' }
    cargo build --locked --release
    if ($LASTEXITCODE -ne 0) { throw 'Cargo build failed.' }
    $metadata = cargo metadata --locked --no-deps --format-version 1 | ConvertFrom-Json
    $version = ($metadata.packages | Where-Object name -eq 'nkg-office').version
    $exe = Join-Path $metadata.target_directory 'release/nkg-office.exe'
    $portable = Join-Path $OutputDirectory 'portable'
    New-Item -ItemType Directory -Path $portable -Force | Out-Null
    Copy-Item -LiteralPath $exe -Destination $portable -Force
    Copy-Item -LiteralPath 'README.md' -Destination $portable -Force
    $zip = Join-Path $OutputDirectory "nkg-office-$version-windows-x64.zip"
    Compress-Archive -LiteralPath (Join-Path $portable 'nkg-office.exe'),(Join-Path $portable 'README.md') -DestinationPath $zip -Force
    $hash = (Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash
    "$hash  $(Split-Path -Leaf $zip)" | Set-Content -LiteralPath "$zip.sha256" -Encoding ascii
    Get-Item -LiteralPath $zip
} finally {
    Pop-Location
}
