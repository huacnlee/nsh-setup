# Compiles architectures.iss for different kinds of computers, as 32-bit and as 64-bit programs, and runs each installer
# on this computer, which is x64 or Arm64. It must install where the script allows it, in 64-bit mode, and end with 1
# elsewhere. Needs an administrator, as the installers do.
param(
    [Parameter(Mandatory)] [string] $Compiler,
    [Parameter(Mandatory)] [string] $Output
)
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force $Output | Out-Null

$isArm = (Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager\Environment').PROCESSOR_ARCHITECTURE -eq 'ARM64'
$app = "$env:ProgramW6432\Architectures Test"
$other = "${env:ProgramFiles(x86)}\Architectures Test"
$failures = 0

function Invoke-Program([string] $path, [string] $log) {
    $process = Start-Process $path @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', "/LOG=`"$log`"") -PassThru
    # Without this, the exit code is not kept.
    $null = $process.Handle
    if (-not $process.WaitForExit(120000)) { $process.Kill(); return 'timeout' }
    $process.ExitCode
}

# The expression, and whether it allows x64 and Arm64. Windows 11 on Arm runs x64 programs, and is no x64 computer.
$cases = @(
    @('', $true, $true),
    @('x64compatible', $true, $true),
    @('x86compatible', $true, $true),
    @('win64', $true, $true),
    @('x64os', $true, $false),
    @('x64compatible and not arm64', $true, $false),
    @('arm64', $false, $true),
    @('x86os', $false, $false)
)
foreach ($architecture in 'x86', 'x64') {
    foreach ($case in $cases) {
        $allowed = $case[0]
        $expected = if ($case[1 + [int] $isArm]) { 0 } else { 1 }
        $name = "$architecture, ArchitecturesAllowed=$allowed"
        $parameters = @('/Q', "/DArchitecture=$architecture", "/O$Output")
        if ($allowed) { $parameters += "/DAllowed=$allowed" }
        & $Compiler @parameters "$PSScriptRoot\architectures.iss"
        if ($LASTEXITCODE -ne 0) { throw "The script does not compile: $name" }

        $log = "$Output\$architecture-$($allowed -replace ' ', '-').log"
        $code = Invoke-Program "$Output\architectures-setup.exe" $log
        $isIn64 = Test-Path "$app\architectures.iss"
        $isIn32 = Test-Path "$other\architectures.iss"
        $isRight = $code -eq $expected -and $isIn64 -eq ($expected -eq 0) -and -not $isIn32
        Write-Host "$(if ($isRight) { 'ok' } else { 'FAILED' }): $name returns $code, and $expected is right (64-bit: $isIn64, 32-bit: $isIn32)"
        if (-not $isRight) {
            $failures++
            Select-String 'architecture|Machine types|install mode' $log | ForEach-Object { Write-Host "    $($_.Line)" }
        }

        foreach ($directory in $app, $other) {
            if (-not (Test-Path "$directory\unins000.exe")) { continue }
            $code = Invoke-Program "$directory\unins000.exe" "$log.uninstall.log"
            # A copy of the uninstaller removes the last files after the first one has ended.
            for ($i = 0; $i -lt 50 -and (Test-Path $directory); $i++) { Start-Sleep -Milliseconds 200 }
            if ($code -ne 0 -or (Test-Path $directory)) { throw "The uninstaller returns $code, and the directory is there: $(Test-Path $directory)" }
        }
    }
}
if ($failures) { throw "$failures installers do not do what Inno Setup's do." }
