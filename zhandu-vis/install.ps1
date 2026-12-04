# Install/upgrade a verified GitHub release without Rust or administrator access.
& {
    $ErrorActionPreference = 'Stop'
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
    if ($env:OS -ne 'Windows_NT') { throw 'Use install.sh on macOS or Linux.' }
    $arch = if ($env:PROCESSOR_ARCHITEW6432) { $env:PROCESSOR_ARCHITEW6432 } else { $env:PROCESSOR_ARCHITECTURE }
    if ($arch -ne 'AMD64') { throw 'The prebuilt Windows binary supports x64. Other architectures need a source build.' }
    if ($env:ZHANDU_VIS_WITH_SCANNER -and $env:ZHANDU_VIS_WITH_SCANNER -notin @('0','1')) { throw 'ZHANDU_VIS_WITH_SCANNER must be 0 or 1.' }
    $releaseUrl = 'https://github.com/zhanxw/zhandu/releases'
    $version = $env:ZHANDU_VIS_VERSION
    if (-not $version) {
        for ($page = 1; $page -le 100; $page++) {
            $releases = @(Invoke-RestMethod -Uri "https://api.github.com/repos/zhanxw/zhandu/releases?per_page=100&page=$page")
            $release = $releases | Where-Object { -not $_.draft -and -not $_.prerelease -and $_.tag_name -cmatch '^zhandu-vis-v[0-9]+\.[0-9]+\.[0-9]+$' } | Select-Object -First 1
            if ($release) { $version = $release.tag_name; break }
            if ($releases.Count -eq 0) { break }
        }
        if (-not $version) { throw 'No stable zhandu-vis release found; set ZHANDU_VIS_VERSION explicitly.' }
    }
    $version = $version -creplace '^zhandu-vis-', ''
    if ($version -cnotmatch '^v[0-9]+\.[0-9]+\.[0-9]+\z') { throw 'Version must have the form v0.1.0.' }
    $folder = "zhandu-vis-$version-x86_64-pc-windows-msvc"
    $archive = "$folder.zip"
    $work = Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid().ToString())
    $staged = $null
    New-Item -ItemType Directory -Path $work | Out-Null
    try {
        Write-Host "Downloading zhandu-vis $version (Windows x64)..."
        $zip = Join-Path $work $archive
        Invoke-WebRequest -UseBasicParsing -Uri "$releaseUrl/download/zhandu-vis-$version/$archive" -OutFile $zip
        $manifest = Join-Path $work 'SHA256SUMS'
        Invoke-WebRequest -UseBasicParsing -Uri "$releaseUrl/download/zhandu-vis-$version/SHA256SUMS" -OutFile $manifest
        $hashes = @(Get-Content $manifest | ForEach-Object {
            $parts = $_ -split '\s+'
            if ($parts.Length -eq 2 -and $parts[1] -ceq $archive) { $parts[0] }
        })
        if ($hashes.Count -ne 1 -or (Get-FileHash $zip -Algorithm SHA256).Hash -ine $hashes[0]) {
            throw 'Missing checksum or checksum mismatch; existing installation was not changed.'
        }
        Expand-Archive -LiteralPath $zip -DestinationPath $work
        $binary = Join-Path (Join-Path $work $folder) 'zhandu-vis.exe'
        $actual = & $binary --version
        if ($LASTEXITCODE -ne 0 -or $actual -cne "zhandu-vis $($version.Substring(1))") {
            throw 'Downloaded binary cannot run or has an unexpected version.'
        }
        $installDir = if ($env:ZHANDU_VIS_INSTALL_DIR) { $env:ZHANDU_VIS_INSTALL_DIR } else { Join-Path $env:LOCALAPPDATA 'zhandu-vis\bin' }
        $installDir = [IO.Path]::GetFullPath($installDir)
        New-Item -ItemType Directory -Path $installDir -Force | Out-Null
        if ($env:ZHANDU_VIS_WITH_SCANNER -eq '1') {
            $scannerScript = Join-Path $work 'install-scanner.ps1'
            Invoke-WebRequest -UseBasicParsing -Uri 'https://raw.githubusercontent.com/zhanxw/zhandu/main/install.ps1' -OutFile $scannerScript
            $previousScannerDir = $env:ZHANDU_INSTALL_DIR
            try {
                $env:ZHANDU_INSTALL_DIR = $installDir
                & ([scriptblock]::Create((Get-Content -Raw -LiteralPath $scannerScript)))
            } finally { $env:ZHANDU_INSTALL_DIR = $previousScannerDir }
        }
        $destination = Join-Path $installDir 'zhandu-vis.exe'
        $staged = Join-Path $installDir ([guid]::NewGuid().ToString() + '.exe')
        Copy-Item -LiteralPath $binary -Destination $staged
        if (Test-Path -LiteralPath $destination) {
            # PowerShell converts $null to an empty string for this .NET string argument.
            [IO.File]::Replace($staged, $destination, [NullString]::Value)
        } else {
            [IO.File]::Move($staged, $destination)
        }
        $staged = $null
        # Custom directories do not modify PATH, which also permits isolated tests.
        if (-not $env:ZHANDU_VIS_INSTALL_DIR) {
            $userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
            if ($installDir -notin ($userPath -split ';')) {
                [Environment]::SetEnvironmentVariable('Path', "$installDir;$userPath", 'User')
            }
            if ($installDir -notin ($env:Path -split ';')) { $env:Path = "$installDir;$env:Path" }
        }
        Write-Host "Installed $actual to $destination"
        Write-Host 'Run this installer again to upgrade. Close zhandu-vis before upgrading.'
    } finally {
        if ($staged -and (Test-Path -LiteralPath $staged)) { Remove-Item -LiteralPath $staged -Force }
        Remove-Item -LiteralPath $work -Recurse -Force
    }
}
