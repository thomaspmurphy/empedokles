# Installs empedokles on Windows: https://github.com/thomaspmurphy/empedokles
& {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

    $base = if ($env:EMPEDOKLES_DOWNLOAD_URL) { $env:EMPEDOKLES_DOWNLOAD_URL } else { 'https://github.com/thomaspmurphy/empedokles/releases/latest/download' }
    $dir = if ($env:EMPEDOKLES_INSTALL_DIR) { $env:EMPEDOKLES_INSTALL_DIR } else { Join-Path $env:LOCALAPPDATA 'Programs\empedokles' }
    $exe = Join-Path $dir 'empedokles.exe'
    New-Item -ItemType Directory -Force $dir | Out-Null

    Write-Host "Downloading empedokles to $dir"
    Invoke-WebRequest -UseBasicParsing "$base/empedokles-windows.exe" -OutFile "$exe.new"
    # Windows cannot overwrite a running program, but it can rename one.
    if (Test-Path $exe) {
        Get-ChildItem $dir -Filter '*.old' | Remove-Item -ErrorAction SilentlyContinue
        Move-Item $exe "$exe.$([guid]::NewGuid().ToString('N')).old"
    }
    Move-Item "$exe.new" $exe

    $path = [Environment]::GetEnvironmentVariable('Path', 'User')
    if (($path -split ';') -notcontains $dir) {
        [Environment]::SetEnvironmentVariable('Path', (@($path, $dir) -ne '' -join ';'), 'User')
        Write-Host 'Added it to your PATH, for new terminals.'
    }

    & $exe setup
    if ($LASTEXITCODE) { throw 'empedokles setup did not finish.' }
}
