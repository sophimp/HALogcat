# Windows PowerShell 5.1 or PowerShell 7. Run from any working directory.
[CmdletBinding()]
param(
    [string]$AdbPath,
    [string]$HdcPath,
    [switch]$NoTools
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
if ($env:OS -ne 'Windows_NT') { throw 'Run this script on Windows.' }
$root = Split-Path -Parent $PSScriptRoot
$target = 'x86_64-pc-windows-msvc'
$build = Join-Path $root 'target\portable-build'
$out = Join-Path $root 'target\dist'
$versionLine = Select-String -LiteralPath (Join-Path $root 'Cargo.toml') -Pattern '^version\s*=\s*"([0-9.]+)"'
$version = $versionLine.Matches[0].Groups[1].Value
$edition = if ($NoTools) { 'portable-lite' } else { 'portable' }
$name = "HALogcat-v$version-$edition-windows-x64"
$zip = Join-Path $out "$name.zip"

function Resolve-ConnectorPath([string]$Path, [string]$Name) {
    if (!$Path) { return (Get-Command "$Name.exe" -CommandType Application | Select-Object -First 1).Source }
    if (Test-Path -LiteralPath $Path -PathType Container) { $Path = Join-Path $Path "$Name.exe" }
    return (Resolve-Path -LiteralPath $Path).Path
}

function Copy-Connector([string]$Exe, [string]$Name, [string[]]$Libraries) {
    $source = Split-Path -Parent $Exe
    $dest = Join-Path $bundle "tools\$Name"
    New-Item -ItemType Directory -Path $dest -Force | Out-Null
    Copy-Item -LiteralPath $Exe -Destination (Join-Path $dest "$Name.exe")
    foreach ($file in ($Libraries + @('NOTICE.txt'))) {
        Copy-Item -LiteralPath (Join-Path $source $file) -Destination $dest
    }
    foreach ($file in @('source.properties','oh-uni-package.json')) {
        $metadata = Join-Path $source $file
        if (Test-Path -LiteralPath $metadata) { Copy-Item -LiteralPath $metadata -Destination $dest }
    }
}

if (!$NoTools) {
    $adb = Resolve-ConnectorPath $AdbPath 'adb'
    $hdc = Resolve-ConnectorPath $HdcPath 'hdc'
}
$previous = @{}
foreach ($key in @('PATH','RUSTFLAGS','CARGO_ENCODED_RUSTFLAGS','CARGO_HOME','RUSTUP_HOME')) {
    $previous[$key] = [Environment]::GetEnvironmentVariable($key)
}
New-Item -ItemType Directory -Path $out -Force | Out-Null
$stage = Join-Path $out ([guid]::NewGuid().ToString('N'))
$bundle = Join-Path $stage $name
New-Item -ItemType Directory -Path $bundle -Force | Out-Null
Push-Location -LiteralPath $root
try {
    # Also support a project-local rustup installation outside the repository.
    $dev = Join-Path $env:LOCALAPPDATA 'HALogcat-dev'
    if (!(Get-Command cargo.exe -ErrorAction SilentlyContinue) -and (Test-Path -LiteralPath "$dev\cargo\bin\cargo.exe")) {
        $env:CARGO_HOME = "$dev\cargo"
        $env:RUSTUP_HOME = "$dev\rustup"
        $env:PATH = "$dev\cargo\bin;$env:PATH"
    }
    $env:CARGO_ENCODED_RUSTFLAGS = $null
    $env:RUSTFLAGS = '-C target-feature=+crt-static'
    cargo.exe build --locked --release --target $target --target-dir $build
    if ($LASTEXITCODE -ne 0) { throw 'HALogcat release build failed.' }
    Copy-Item -LiteralPath "$build\$target\release\halogcat.exe" -Destination "$bundle\HALogcat.exe"
    foreach ($file in @('LICENSE','README.md','README_en.md','config.default.toml','PLAN.md')) {
        Copy-Item -LiteralPath (Join-Path $root $file) -Destination $bundle
    }
    New-Item -ItemType File -Path "$bundle\portable.flag" | Out-Null
    if (!$NoTools) {
        Copy-Connector $adb 'adb' @('AdbWinApi.dll','AdbWinUsbApi.dll')
        Copy-Connector $hdc 'hdc' @('libusb_shared.dll')
    }
    # Only package the new staging directory. Never copy a used data directory.
    $archive = Join-Path $stage "$name.zip"
    Compress-Archive -LiteralPath $bundle -DestinationPath $archive -CompressionLevel Optimal
    $check = Join-Path $stage 'check'
    Expand-Archive -LiteralPath $archive -DestinationPath $check
    $unpacked = Join-Path $check $name
    foreach ($file in Get-ChildItem -LiteralPath $bundle -Recurse -File) {
        $copy = Join-Path $unpacked $file.FullName.Substring($bundle.Length + 1)
        if ((Get-FileHash -LiteralPath $file.FullName).Hash -ne (Get-FileHash -LiteralPath $copy).Hash) {
            throw "Archive check failed for $copy"
        }
    }
    if (!$NoTools) {
        $env:PATH = "$env:SystemRoot\System32;$env:SystemRoot"
        & "$unpacked\tools\adb\adb.exe" version
        if ($LASTEXITCODE -ne 0) { throw 'Bundled adb failed.' }
        & "$unpacked\tools\hdc\hdc.exe" -v
        if ($LASTEXITCODE -ne 0) { throw 'Bundled hdc failed.' }
    }
    Copy-Item -LiteralPath $archive -Destination $zip -Force
    $hash = (Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash
    "$hash  $name.zip" | Set-Content -LiteralPath "$zip.sha256" -Encoding ASCII
    Write-Output "Created $zip"
} finally {
    Pop-Location
    foreach ($key in $previous.Keys) { [Environment]::SetEnvironmentVariable($key,$previous[$key]) }
    $absolute = [IO.Path]::GetFullPath($stage)
    if ((Split-Path -Parent $absolute) -eq $out -and (Split-Path -Leaf $absolute) -match '^[0-9a-f]{32}$') {
        Remove-Item -LiteralPath $absolute -Recurse -Force
    }
}
