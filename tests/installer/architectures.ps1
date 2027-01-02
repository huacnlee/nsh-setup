# Compiles architectures.iss for different kinds of computers, as 32-bit and as 64-bit programs, and runs each installer
# on this computer, which is x64 or Arm64. It must install where the script allows it, in 64-bit mode, and end with 1
# elsewhere. Needs an administrator, as the installers do.
param(
    [Parameter(Mandatory)] [string] $Compiler,
    [Parameter(Mandatory)] [string] $Output
)
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force $Output | Out-Null

# The variable of this process names the kind of the process.
$isArm = (Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager\Environment').PROCESSOR_ARCHITECTURE -eq 'ARM64'
Write-Host "This computer is $(if ($isArm) { 'Arm64' } else { 'x64' })."

function Start-Program([string] $path, [string] $log) {
    $process = Start-Process $path @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', "/LOG=`"$log`"") -PassThru
    # Without this, the exit code is not kept.
    $null = $process.Handle
    $process
}

function Get-ExitCode($process) {
    if ($process.WaitForExit(120000)) { return $process.ExitCode }
    # Setup.exe is a child of the program that was started.
    taskkill /T /F /PID $process.Id | Out-Null
    'no exit code in time'
}

# The expression, and whether it allows x64 and Arm64. Windows 11 on Arm runs x64 programs, and is no x64 computer.
$expressions = @(
    @('', $true, $true),
    @('x64compatible', $true, $true),
    @('x86compatible', $true, $true),
    @('win64', $true, $true),
    @('x64os', $true, $false),
    @('x64compatible and not arm64', $true, $false),
    @('arm64', $false, $true),
    @('x86os', $false, $false)
)
$cases = foreach ($architecture in 'x86', 'x64') {
    foreach ($expression in $expressions) {
        $name = "Architectures Test $architecture $($expression[0])".Trim()
        $parameters = @('/Q', "/DArchitecture=$architecture", "/DName=$name", "/O$Output")
        if ($expression[0]) { $parameters += "/DAllowed=$($expression[0])" }
        & $Compiler @parameters "$PSScriptRoot\architectures.iss"
        if ($LASTEXITCODE -ne 0) { throw "The script does not compile: $name" }
        [pscustomobject] @{
            Title = "$architecture, ArchitecturesAllowed=$($expression[0])"
            Setup = "$Output\$name.exe"
            Log = "$Output\$name.log"
            Directories = @("$env:ProgramW6432\$name", "${env:ProgramFiles(x86)}\$name")
            Expected = if ($expression[1 + [int] $isArm]) { 0 } else { 1 }
            Process = $null
        }
    }
}

$failures = 0
for ($first = 0; $first -lt $cases.Count; $first += 4) {
    $group = $cases[$first..($first + 3)]
    foreach ($case in $group) { $case.Process = Start-Program $case.Setup $case.Log }
    $uninstallers = foreach ($case in $group) {
        $code = Get-ExitCode $case.Process
        $isIn64, $isIn32 = $case.Directories | ForEach-Object { Test-Path "$_\architectures.iss" }
        $isRight = $code -eq $case.Expected -and $isIn64 -eq ($case.Expected -eq 0) -and -not $isIn32
        Write-Host "$(if ($isRight) { 'ok' } else { 'FAILED' }): $($case.Title) returns $code, and $($case.Expected) is right (64-bit: $isIn64, 32-bit: $isIn32)"
        if (-not $isRight) {
            $failures++
            if (Test-Path $case.Log) {
                Select-String 'Windows architecture|Machine types|64-bit install mode' $case.Log | ForEach-Object { Write-Host "    $($_.Line)" }
            }
        }
        foreach ($directory in $case.Directories) {
            if (Test-Path "$directory\unins000.exe") {
                [pscustomobject] @{ Directory = $directory; Process = Start-Program "$directory\unins000.exe" "$($case.Log).uninstall.log" }
            }
        }
    }
    foreach ($uninstaller in $uninstallers) {
        $code = Get-ExitCode $uninstaller.Process
        # A copy of the uninstaller removes the last files after the first one has ended.
        for ($i = 0; $i -lt 50 -and (Test-Path $uninstaller.Directory); $i++) { Start-Sleep -Milliseconds 200 }
        if ($code -ne 0 -or (Test-Path $uninstaller.Directory)) { throw "The uninstaller in $($uninstaller.Directory) returns $code, or leaves files." }
    }
}
if ($failures) { throw "$failures installers do not do what the script says." }
