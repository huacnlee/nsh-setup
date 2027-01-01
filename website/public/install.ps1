# Installs the published compiler of NSH Setup for the current user of Windows. It needs no administrator.
#   irm https://huacnlee.github.io/nsh-setup/install.ps1 | iex
# It works in Windows PowerShell 5.1 and in PowerShell 7. Keep this file ASCII: it is served without a character set.
[CmdletBinding()]
param(
    [string] $Version = $(if ($env:NSH_SETUP_VERSION) { $env:NSH_SETUP_VERSION } else { 'latest' }),
    [string] $InstallDir = $(if ($env:NSH_SETUP_INSTALL_DIR) { $env:NSH_SETUP_INSTALL_DIR } else { Join-Path $env:LOCALAPPDATA 'Programs\nsh-setup' }),
    [switch] $Uninstall
)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
if ($env:OS -ne 'Windows_NT') { throw 'This script is for Windows. Use install.sh on Linux and macOS.' }
if (-not [Environment]::Is64BitOperatingSystem) { throw 'The compiler needs a 64-bit Windows.' }
$InstallDir = [IO.Path]::GetFullPath($InstallDir).TrimEnd('\')
$repository = 'https://github.com/huacnlee/nsh-setup'

# Whether a directory holds the compiler, so that nothing else is replaced or removed.
function Test-Ours([string] $directory) {
    @('ISCC.exe', 'Setup.e64', 'SetupLdr.e64' | Where-Object { -not (Test-Path -LiteralPath (Join-Path $directory $_) -PathType Leaf) }).Count -eq 0
}

# Adds the directory to the PATH of the user, or takes it out. Variables within it stay as they are.
function Set-UserPath([bool] $isAdded) {
    $key = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey('Environment')
    try {
        $before = [string] $key.GetValue('Path', '', [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
        $entries = @($before -split ';' | Where-Object { $_ -and $_.TrimEnd('\') -ine $InstallDir })
        if ($isAdded) { $entries += $InstallDir }
        $after = $entries -join ';'
        if ($after -ne $before) {
            $key.SetValue('Path', $after, [Microsoft.Win32.RegistryValueKind]::ExpandString)
            # Setting any variable this way tells the other programs about the change.
            [Environment]::SetEnvironmentVariable('NSH_SETUP_INSTALLING', $null, 'User')
        }
    } finally { $key.Dispose() }
    $entries = @($env:Path -split ';' | Where-Object { $_ -and $_.TrimEnd('\') -ine $InstallDir })
    if ($isAdded) { $entries += $InstallDir }
    $env:Path = $entries -join ';'
}

if ($Uninstall) {
    if (-not (Test-Ours $InstallDir)) { throw "NSH Setup is not installed in $InstallDir." }
    Remove-Item -LiteralPath $InstallDir -Recurse -Force
    Set-UserPath $false
    Write-Host "Removed $InstallDir."
    return
}
if ((Test-Path -LiteralPath $InstallDir) -and -not (Test-Ours $InstallDir)) {
    throw "$InstallDir is there and is not NSH Setup. Nothing was replaced."
}

if ($Version -eq 'latest') {
    # The page of the latest release is a redirect to that of its tag. The API would count requests by address.
    try {
        $request = [Net.WebRequest]::Create("$repository/releases/latest")
        $request.Method = 'HEAD'
        $request.UserAgent = 'nsh-setup-install'
        $response = $request.GetResponse()
        $Version = $response.ResponseUri.Segments[-1]
        $response.Dispose()
    } catch { throw "GitHub did not tell the latest release. See $repository/releases." }
}
$Version = $Version -replace '^v', ''
if ($Version -notmatch '^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$') { throw "`"$Version`" is no version, such as 0.1.1." }

$asset = 'nsh-setup-windows-x86_64.zip'
$parent = Split-Path -Parent $InstallDir
New-Item -ItemType Directory -Path $parent -Force | Out-Null
# Beside the directory, so that putting it in place is a rename.
$work = Join-Path $parent ('.nsh-setup-' + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $work | Out-Null
try {
    Write-Host "Downloading NSH Setup $Version..."
    $base = "$repository/releases/download/v$Version"
    Invoke-WebRequest -UseBasicParsing -Uri "$base/$asset" -OutFile "$work\$asset"
    Invoke-WebRequest -UseBasicParsing -Uri "$base/SHA256SUMS" -OutFile "$work\SHA256SUMS"
    $expected = @(Get-Content -LiteralPath "$work\SHA256SUMS" | ForEach-Object {
        if ($_ -match '^([a-fA-F0-9]{64})\s+\*?(.+)$' -and $Matches[2] -ceq $asset) { $Matches[1] }
    })
    if ($expected.Count -ne 1) { throw "There is no checksum for $asset." }
    if ((Get-FileHash -LiteralPath "$work\$asset" -Algorithm SHA256).Hash -ine $expected[0]) { throw 'The checksum is wrong. Nothing was installed.' }

    Expand-Archive -LiteralPath "$work\$asset" -DestinationPath "$work\new"
    $new = "$work\new\nsh-setup"
    if (-not (Test-Ours $new)) { throw 'The archive is not complete. Nothing was installed.' }
    $previous = "$work\previous"
    if (Test-Path -LiteralPath $InstallDir) {
        try { Move-Item -LiteralPath $InstallDir -Destination $previous } catch { throw 'The installed compiler is running. Try again when it has ended.' }
    }
    try { Move-Item -LiteralPath $new -Destination $InstallDir }
    catch {
        if (Test-Path -LiteralPath $previous) { Move-Item -LiteralPath $previous -Destination $InstallDir }
        throw 'Could not replace the installed version. It was kept.'
    }
} finally {
    Remove-Item -LiteralPath $work -Recurse -Force -ErrorAction SilentlyContinue
}
Set-UserPath $true
Write-Host "Installed NSH Setup $Version in $InstallDir."
$compiler = Join-Path $InstallDir 'ISCC.exe'
$found = Get-Command ISCC -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
if ($found -and $found.Path -ine $compiler) {
    # The PATH of the computer comes before that of a user.
    Write-Warning "ISCC runs $($found.Path), which comes first in PATH. Run NSH Setup by its path:"
    Write-Host "& `"$compiler`" my-app.iss"
} else {
    Write-Host 'Run it with: ISCC my-app.iss'
}
