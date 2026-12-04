param([Parameter(Mandatory=$true)][string]$Binary)
$ErrorActionPreference = 'Stop'
$Binary = (Resolve-Path $Binary).Path
$installer = Join-Path (Split-Path $PSScriptRoot -Parent) 'install.ps1'
$root = Join-Path ([IO.Path]::GetTempPath()) ('zhandu-vis-installer-' + [guid]::NewGuid())
$originalDir = $env:ZHANDU_VIS_INSTALL_DIR
$originalCombined = $env:ZHANDU_VIS_WITH_SCANNER
$env:ZHANDU_VIS_WITH_SCANNER = $null
$originalVersion = $env:ZHANDU_VIS_VERSION
$version = 'v' + ((& $Binary --version) -replace '^zhandu-vis ', '')
$originalFixtures = $env:ZHANDU_VIS_TEST_FIXTURES
$env:ZHANDU_VIS_TEST_FIXTURES = $root
$folder = "zhandu-vis-$version-x86_64-pc-windows-msvc"
$archive = "$folder.zip"
New-Item -ItemType Directory -Path (Join-Path $root $folder) -Force | Out-Null
Copy-Item $Binary (Join-Path (Join-Path $root $folder) 'zhandu-vis.exe')
Compress-Archive -Path (Join-Path $root $folder) -DestinationPath (Join-Path $root $archive)
$manifest = Join-Path $root 'SHA256SUMS'
$hash = (Get-FileHash (Join-Path $root $archive) -Algorithm SHA256).Hash
Set-Content $manifest "$hash  $archive"
Set-Content (Join-Path $root 'version') $version
# Replace only the download transport; exercise the actual installer/executable.
function Invoke-WebRequest {
    param([string]$Uri, [string]$OutFile, [switch]$UseBasicParsing)
    $fixtureRoot = $env:ZHANDU_VIS_TEST_FIXTURES
    $fixtureVersion = (Get-Content (Join-Path $fixtureRoot 'version')).Trim()
    if ($Uri -eq 'https://raw.githubusercontent.com/zhanxw/zhandu/main/install.ps1') { Copy-Item (Join-Path $fixtureRoot 'scanner.ps1') $OutFile; return }
    if (-not $Uri.StartsWith('https://github.com/zhanxw/zhandu/releases/')) { throw 'Unexpected URL' }
    if (-not $Uri.Contains("/download/zhandu-vis-$fixtureVersion/")) { throw 'Missing release' }
    Copy-Item (Join-Path $fixtureRoot ($Uri.Split('/')[-1])) $OutFile
}
function Invoke-RestMethod {
    param([string]$Uri)
    if (-not $Uri.StartsWith('https://api.github.com/repos/zhanxw/zhandu/releases?')) { throw 'Unexpected API URL' }
    if ($Uri.EndsWith('&page=1')) {
        return @(
            [pscustomobject]@{tag_name='v9.0.0';draft=$false;prerelease=$false},
            [pscustomobject]@{tag_name='zhandu-vis-v9.0.0';draft=$true;prerelease=$false},
            [pscustomobject]@{tag_name='zhandu-vis-v8.0.0';draft=$false;prerelease=$true}
        )
    }
    $fixtureVersion = (Get-Content (Join-Path $env:ZHANDU_VIS_TEST_FIXTURES 'version')).Trim()
    return @([pscustomobject]@{tag_name="zhandu-vis-$fixtureVersion";draft=$false;prerelease=$false})
}
function Assert-Installed {
    if ((& (Join-Path $env:ZHANDU_VIS_INSTALL_DIR 'zhandu-vis.exe') --version) -ne "zhandu-vis $($version.Substring(1))") { throw 'Wrong installed version' }
}
function Expect-Failure {
    $failed = $false
    try { & $installer } catch { $failed = $true }
    if (-not $failed) { throw 'Expected installer to reject this input' }
}
try {
    $env:ZHANDU_VIS_INSTALL_DIR = Join-Path $root 'install with spaces'
    $env:ZHANDU_VIS_VERSION = $version
    & $installer
    Assert-Installed
    # An existing executable is replaced only after verification.
    $destination = Join-Path $env:ZHANDU_VIS_INSTALL_DIR 'zhandu-vis.exe'
    Set-Content $destination 'old installation'
    $env:ZHANDU_VIS_VERSION = $null
    & $installer
    Assert-Installed
    & $installer
    Assert-Installed
    Set-Content (Join-Path $root 'scanner.ps1') 'Set-Content (Join-Path $env:ZHANDU_INSTALL_DIR "scanner-marker") "installed"'
    $env:ZHANDU_VIS_WITH_SCANNER = '1'
    & $installer
    if (-not (Test-Path (Join-Path $env:ZHANDU_VIS_INSTALL_DIR 'scanner-marker'))) { throw 'Scanner installed in wrong directory' }
    Remove-Item (Join-Path $env:ZHANDU_VIS_INSTALL_DIR 'scanner-marker')
    $before = (Get-FileHash $destination).Hash
    Set-Content (Join-Path $root 'scanner.ps1') 'throw "Scanner install failed"'
    Expect-Failure
    if ((Get-FileHash $destination).Hash -ne $before) { throw 'Scanner failure changed viewer' }
    $env:ZHANDU_VIS_WITH_SCANNER = $null
    $env:ZHANDU_VIS_VERSION = '../invalid'
    Expect-Failure
    $env:ZHANDU_VIS_VERSION = 'v99.99.99'
    Expect-Failure
    $env:ZHANDU_VIS_VERSION = $null
    Set-Content $manifest (('0' * 64) + "  $archive")
    Expect-Failure
    Set-Content $manifest ''
    Expect-Failure
    if ((Get-FileHash $destination).Hash -ne $before) { throw 'Failed update damaged the installed binary' }
    if (@(Get-ChildItem $env:ZHANDU_VIS_INSTALL_DIR).Count -ne 1) { throw 'Staged files were not cleaned up' }
    Write-Host 'PASS: install, upgrade, reinstall, pinning, invalid version, missing downloads, checksum rejection, preservation, cleanup'
} finally {
    $env:ZHANDU_VIS_WITH_SCANNER = $originalCombined
    $env:ZHANDU_VIS_TEST_FIXTURES = $originalFixtures
    $env:ZHANDU_VIS_INSTALL_DIR = $originalDir
    $env:ZHANDU_VIS_VERSION = $originalVersion
    Remove-Item $root -Recurse -Force
}
