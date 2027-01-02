# Compiles smoke.iss, and installs and uninstalls it on this computer: silently, and then page by page with the
# keyboard. Pictures of the pages go to -Pictures. With -Architecture x86, the installers are 32-bit programs, and -Library
# is abi.dll.
param(
    [Parameter(Mandatory)] [string] $Compiler,
    [Parameter(Mandatory)] [string] $Output,
    [ValidateSet('x64', 'x86')] [string] $Architecture = 'x64',
    [string] $Library,
    [string] $Pictures = "$Output\pictures"
)
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force $Output, $Pictures | Out-Null

$app = "$env:LOCALAPPDATA\Programs\Smoke Test"
$key = 'HKCU:\Software\nsh-setup-smoke'
$entry = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\nsh-setup-smoke_is1'

function Assert([bool] $isTrue, [string] $what) {
    if (-not $isTrue) { throw "Failed: $what" }
    Write-Host "ok: $what"
}

function Start-Program([string] $path, [string[]] $parameters, [string] $log) {
    $process = Start-Process $path ($parameters + "/LOG=`"$log`"") -PassThru
    # Without this, the exit code is not kept.
    $null = $process.Handle
    $process
}

function Wait-Program($process, [string] $what, [string] $log) {
    $ended = $process.WaitForExit(120000)
    if (-not $ended -or $process.ExitCode -ne 0) {
        if (Test-Path $log) { Get-Content $log | Write-Host }
        if (-not $ended) { $process.Kill($true) }
    }
    Assert $ended "$what ends"
    Assert ($process.ExitCode -eq 0) "$what returns 0, and not $($process.ExitCode)"
}

function Assert-Installed {
    Assert (Test-Path "$app\smoke.iss") 'the file is there'
    Assert (Test-Path "$app\extra\smoke.ps1") 'the file of the component is there'
    Assert ((Get-Content "$app\name.txt") -eq 'Nobody') '[Code] wrote its file'
    Assert ((Get-Content "$app\user.txt") -eq $app) 'a program ran as the original user'
    Assert ((Get-Content "$app\post.txt") -eq $app) 'the program of the last page ran'
    Assert ((Get-ItemProperty $key).Dir -eq $app) 'the registry value is there'
    Assert ((Get-ItemProperty $entry).DisplayName -like 'Smoke Test*') 'Windows lists the app'
}

function Uninstall([string] $log = "$Output\uninstall.log") {
    Wait-Program (Start-Program "$app\unins000.exe" @('/VERYSILENT', '/SUPPRESSMSGBOXES') $log) 'the uninstaller' $log
    # A copy of the uninstaller removes the last files after the first one has ended.
    for ($i = 0; $i -lt 50 -and (Test-Path $app); $i++) { Start-Sleep -Milliseconds 200 }
    Assert (-not (Test-Path $app)) 'the directory is gone'
    Assert (-not (Test-Path $key)) 'the registry key is gone'
    Assert (-not (Test-Path $entry)) 'Windows does not list the app'
}

function Test-Upgrade {
    $Output = (Resolve-Path -LiteralPath $Output).Path
    $id = "nsh-setup-upgrade-$(New-Guid)"
    $app = "$Output\$id"
    $key = "HKCU:\Software\$id"
    $uninstall = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall'
    $entry = "$uninstall\${id}_is1"
    foreach ($version in 1, 2) {
        $payload = "$Output\upgrade-$version.txt"
        Set-Content -LiteralPath $payload -Value $version
        $defines = @("/DArchitecture=$Architecture", "/DId=$id", "/DVersion=$version", "/DPayload=$payload")
        & $Compiler /Q "/O$Output" @defines "$PSScriptRoot\upgrade.iss"
        Assert ($LASTEXITCODE -eq 0) "version $version compiles"

        $parameters = @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART')
        # The upgrade must pick up both choices from the previous installation.
        if ($version -eq 1) { $parameters += @("/DIR=`"$app`"", '/TASKS=extra') }
        $log = "$Output\upgrade-$version.log"
        Wait-Program (Start-Program "$Output\upgrade-$version.exe" $parameters $log) "version $version" $log
        Assert ((Get-Content "$app\current.txt") -eq $version) "the file is at version $version in the chosen directory"
        Assert (Test-Path "$app\extra-$version.iss") "the task ran for version $version"
        Assert ((Get-ItemProperty $key).Version -eq $version) "the registry value is at version $version"
        Assert ((Get-ItemProperty $entry).DisplayVersion -eq "$version.0") "Windows lists version $version"
    }
    Assert (@(Get-Item "$uninstall\$id*").Count -eq 1) 'Windows lists the app only once'
    Assert (@(Get-ChildItem "$app\unins*.exe").Count -eq 1) 'there is only one uninstaller'
    Assert (@(Get-ChildItem "$app\unins*.dat").Count -eq 1) 'there is only one uninstall log'
    Assert (Test-Path "$app\extra-1.iss") 'the uninstaller still has a file from the first version to remove'
    Uninstall "$Output\upgrade-uninstall.log"
    Assert (((Get-Content "$Output\$id.txt") -join ',') -eq '2') 'only the last command with the same RunOnceId ran'
}

Add-Type -AssemblyName System.Windows.Forms, System.Drawing
function Save-Picture([string] $name) {
    $bounds = [System.Windows.Forms.SystemInformation]::VirtualScreen
    $picture = New-Object System.Drawing.Bitmap $bounds.Width, $bounds.Height
    $graphics = [System.Drawing.Graphics]::FromImage($picture)
    $graphics.CopyFromScreen($bounds.Location, [System.Drawing.Point]::Empty, $bounds.Size)
    $picture.Save("$Pictures\$name.png")
    $graphics.Dispose()
    $picture.Dispose()
}

& $Compiler /Q "/DArchitecture=$Architecture" "/O$Output" "$PSScriptRoot\smoke.iss"
Assert ($LASTEXITCODE -eq 0) 'the script compiles'
$setup = "$Output\smoke-setup.exe"

Write-Host '== silent'
$log = "$Output\silent.log"
Wait-Program (Start-Program $setup @('/VERYSILENT', '/SUPPRESSMSGBOXES') $log) 'Setup' $log
Assert-Installed
Uninstall

Write-Host '== a script that stops the installation'
& $Compiler /Q "/DArchitecture=$Architecture" "/O$Output" "$PSScriptRoot\cancel.iss"
Assert ($LASTEXITCODE -eq 0) 'the script that stops compiles'
$stopped = "$env:LOCALAPPDATA\Programs\Cancel Test"
# Whether anything is left, and the exit codes, are those of the original, which ignores Close without a window.
foreach ($case in @(
        @('/SILENT', 'before close', 5),
        @('/SILENT', 'after close', 5),
        @('/SILENT', 'after constant', 5),
        @('/VERYSILENT', 'after constant', 5),
        @('/SILENT', 'before abort', 0),
        @('/SILENT', 'after abort', 0),
        @('/VERYSILENT', 'after close', 0))) {
    $silent, $mode, $expected = $case
    $what = "$silent, $mode"
    $log = "$Output\cancel $($silent.Trim('/')) $mode.log"
    $process = Start-Program "$Output\cancel-setup.exe" @($silent, '/SUPPRESSMSGBOXES', "/Mode=`"$mode`"") $log
    $ended = $process.WaitForExit(60000)
    if (-not $ended) { taskkill /T /F /PID $process.Id | Out-Null }
    if (-not $ended -or $process.ExitCode -ne $expected) { Get-Content $log | Write-Host }
    Assert $ended "${what}: Setup ends"
    Assert ($process.ExitCode -eq $expected) "${what}: Setup returns $expected, and not $($process.ExitCode)"
    $isThere = @(
        "$stopped\cancel.iss"
        "$([Environment]::GetFolderPath('Programs'))\Cancel Test\Cancel Test.lnk"
        'HKCU:\Software\nsh-setup-cancel'
        'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\nsh-setup-cancel_is1'
    ) | ForEach-Object { Test-Path $_ }
    Assert ($isThere -notcontains ($expected -ne 0)) "${what}: file, shortcut, registry key and uninstaller are there: $isThere"
    if ($expected -eq 0) {
        $log = "$Output\cancel-uninstall.log"
        Wait-Program (Start-Program "$stopped\unins000.exe" @('/VERYSILENT', '/SUPPRESSMSGBOXES') $log) 'the uninstaller' $log
        for ($i = 0; $i -lt 50 -and (Test-Path $stopped); $i++) { Start-Sleep -Milliseconds 200 }
    }
    Assert (-not (Test-Path $stopped)) "${what}: the directory is gone"
}

Write-Host '== in-place upgrade'
Test-Upgrade

Write-Host '== Test-Setup.ps1, as authors use it'
& (Join-Path (Split-Path -Parent $Compiler) 'Test-Setup.ps1') $setup -Log "$Output\test-setup.log"
Assert (Test-Path "$app\smoke.iss") 'the file is there'
Assert (-not (Test-Path "$app\post.txt")) 'the program of the last page did not run'
Uninstall

Write-Host '== a theme with a mistake'
# Each of them once made an installer without a window, or one that looked wrong.
foreach ($mistake in '{"dark":{"menu-border":"var(--popover-border)"}}', '{"dark":{"primry":"#ffffff"}}', '{"light":{"primary":"12px"}}') {
    Set-Content -LiteralPath "$Output\theme.json" "{`"cssVars`":$mistake}"
    & $Compiler /Q "/O$Output" "/DTheme=$Output\theme.json" "$PSScriptRoot\theme.iss"
    Assert ($LASTEXITCODE -eq 2) "the compiler refuses $mistake"
}
# The theme that a release of POBT had.
Set-Content -LiteralPath "$Output\theme.json" '{"cssVars":{"dark":{"menu-border":"#2a2a2d"}}}'
& $Compiler /Q "/O$Output" "/DTheme=$Output\theme.json" "$PSScriptRoot\theme.iss"
Assert ($LASTEXITCODE -eq 0) 'the compiler takes a token for dark windows alone'
& (Join-Path (Split-Path -Parent $Compiler) 'Test-Setup.ps1') "$Output\theme-setup.exe" -OpenOnly -Log "$Output\theme.log"

Write-Host '== with windows'
$log = "$Output\windows.log"
$process = Start-Program $setup @() $log
$shell = New-Object -ComObject WScript.Shell
$isFound = $false
for ($i = 0; $i -lt 60 -and -not $isFound; $i++) {
    Start-Sleep -Milliseconds 500
    $isFound = $shell.AppActivate('Setup - Smoke Test')
}
Save-Picture '00'
Assert $isFound 'the wizard has a window'
# Alt and the space bar open the menu of the window, and the up arrow goes to its last item.
[System.Windows.Forms.SendKeys]::SendWait('% {UP}')
Start-Sleep -Milliseconds 500
Save-Picture 'menu'
[System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
Start-Sleep -Seconds 1
Save-Picture 'about'
# AppActivate ties the input of this process to that of the box, and the wizard gets no keys after that.
Add-Type -Namespace Smoke -Name Window -MemberDefinition '[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string type, string title);'
Assert ([Smoke.Window]::FindWindow([NullString]::Value, 'About Setup') -ne [IntPtr]::Zero) 'the About box opens'
[System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
Start-Sleep -Milliseconds 500
# Enter presses the default button, which is Next, Install or Finish.
for ($page = 1; $page -le 15 -and -not $process.HasExited; $page++) {
    $null = $shell.AppActivate('Setup - Smoke Test')
    Start-Sleep -Milliseconds 300
    [System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
    Start-Sleep -Seconds 2
    if (-not $process.HasExited) { Save-Picture ('{0:d2}' -f $page) }
}
Wait-Program $process 'Setup' $log
Assert-Installed
Uninstall

Write-Host '== keys'
& $Compiler /Q "/DArchitecture=$Architecture" "/O$Output" "$PSScriptRoot\keys.iss"
Assert ($LASTEXITCODE -eq 0) 'the script with the keys compiles'
$heard = "$Output\keys.txt"
$process = Start-Process "$Output\keys-setup.exe" "/OUT=`"$heard`"" -PassThru
# keys.txt is what the original wrote for the same calls.
Add-Type -Namespace Smoke -Name Keyboard -MemberDefinition '[DllImport("user32.dll")] public static extern void keybd_event(byte key, byte scan, uint flags, UIntPtr extra);'
function Move-Key([byte] $key, [bool] $isUp) {
    $isExtended = $key -ge 33 -and $key -le 46
    [Smoke.Keyboard]::keybd_event($key, 0, [int] $isExtended + 2 * [int] $isUp, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 80
}
$shift = 16
foreach ($form in @(
        # A, the left arrow, Delete, Shift and B, Backspace, Q, X, Tab, C, Enter, D, Tab, Escape.
        @('Keys', @(65, 37, 46, @($shift, 66), 8, 81, 88, 9, 67, 13, 68, 9, 27)),
        @('Previewed keys', @(65, 81, 27)),
        # C, Tab, Q, Shift and Tab, D, Enter.
        @('Keys with tabs', @(67, 9, 81, @($shift, 9), 68, 13)),
        # The space bar on two buttons and two boxes, the arrows on three lists, and letters, the left arrow and Home in
        # two fields. Then Escape.
        @('Taken keys', @(32, 9, 32, 9, 32, 9, 32, 9, 40, 40, 38, 32, 9, 40, 40, 32, 9, 40, 32, 9,
                65, 66, 37, 67, 32, 36, 68, 9, 65, 66, 37, 67, 32, 36, 68, 27)))) {
    $isFound = $false
    for ($i = 0; $i -lt 60 -and -not $isFound; $i++) {
        Start-Sleep -Milliseconds 500
        $isFound = $shell.AppActivate($form[0])
    }
    Assert $isFound "the window `"$($form[0])`" is there"
    Start-Sleep -Milliseconds 500
    Save-Picture $form[0]
    foreach ($keys in $form[1]) {
        $keys = @($keys)
        foreach ($key in $keys) { Move-Key $key $false }
        [array]::Reverse($keys)
        foreach ($key in $keys) { Move-Key $key $true }
        Start-Sleep -Milliseconds 150
    }
}
$null = $process.WaitForExit(30000)
$differences = Compare-Object (Get-Content "$PSScriptRoot\keys.txt") (Get-Content $heard) -SyncWindow 0
$differences | Out-String | Write-Host
Assert (-not $differences) 'the script hears the same keys as with Inno Setup'

Write-Host '== handles'
& $Compiler /Q "/DArchitecture=$Architecture" "/O$Output" "$PSScriptRoot\handles.iss"
Assert ($LASTEXITCODE -eq 0) 'the script with the handles compiles'
$answers = "$Output\handles.txt"
$process = Start-Process "$Output\handles-setup.exe" @("/OUT=`"$answers`"", "/LOG=`"$Output\handles.log`"", '/SUPPRESSMSGBOXES') -PassThru
$null = $process.WaitForExit(60000)
$differences = Compare-Object (Get-Content "$PSScriptRoot\handles.txt") (Get-Content $answers) -SyncWindow 0
$differences | Out-String | Write-Host
Assert (-not $differences) 'the handles of controls answer as with Inno Setup'

Write-Host '== drag and drop'
& $Compiler /Q "/DArchitecture=$Architecture" "/O$Output" "$PSScriptRoot\drag.iss"
Assert ($LASTEXITCODE -eq 0) 'the script with the labels compiles'
Add-Type -Namespace Smoke -Name Mouse -MemberDefinition @'
public struct Point { public int X; public int Y; }
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowW(IntPtr type, string title);
[DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr window);
[DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr window, ref Point point);
[DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
[DllImport("user32.dll")] public static extern void mouse_event(uint flags, int x, int y, uint data, UIntPtr extra);
[DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr window, uint message, IntPtr first, IntPtr second);
'@
$heard = "$Output\drag.txt"
$process = Start-Process "$Output\drag-setup.exe" @("/OUT=`"$heard`"", "/LOG=`"$Output\drag.log`"", '/SUPPRESSMSGBOXES') -PassThru
$window = [IntPtr]::Zero
for ($i = 0; $i -lt 60 -and ($window -eq 0 -or -not [Smoke.Mouse]::IsWindowVisible($window)); $i++) {
    Start-Sleep -Milliseconds 500
    $window = [Smoke.Mouse]::FindWindowW([IntPtr]::Zero, 'Drag')
}
Assert ($window -ne 0) 'the window "Drag" is there'
Start-Sleep -Seconds 1
Save-Picture 'Drag'
$titleBar = 32
foreach ($step in '30,30', 'press', '35,32', '90,80', '120,35', 'release', '30,30', 'press', '220,30', 'release',
    '120,30', 'press', 'release', '30,30', 'press', '120,30', 'escape', 'release') {
    switch ($step) {
        'press' { [Smoke.Mouse]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero) }
        'release' { [Smoke.Mouse]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero) }
        'escape' { Move-Key 27 $false; Move-Key 27 $true }
        default {
            $point = New-Object Smoke.Mouse+Point
            $point.X, $point.Y = $step -split ','
            $point.Y += $titleBar
            $null = [Smoke.Mouse]::ClientToScreen($window, [ref] $point)
            $null = [Smoke.Mouse]::SetCursorPos($point.X, $point.Y)
        }
    }
    Start-Sleep -Milliseconds 250
}
$null = [Smoke.Mouse]::PostMessageW($window, 16, [IntPtr]::Zero, [IntPtr]::Zero)
$null = $process.WaitForExit(30000)
$differences = Compare-Object (Get-Content "$PSScriptRoot\drag.txt") (Get-Content $heard) -SyncWindow 0
$differences | Out-String | Write-Host
Assert (-not $differences) 'labels hear the same of a drag as with Inno Setup'

Write-Host '== window procedure'
& $Compiler /Q "/DArchitecture=$Architecture" "/O$Output" "$PSScriptRoot\procedure.iss"
Assert ($LASTEXITCODE -eq 0) 'the script with the window procedure compiles'
$answers = "$Output\procedure.txt"
$log = "$Output\procedure.log"
Wait-Program (Start-Program "$Output\procedure-setup.exe" @("/OUT=`"$answers`"", '/SILENT', '/SUPPRESSMSGBOXES') $log) 'Setup' $log
$differences = Compare-Object (Get-Content "$PSScriptRoot\procedure.txt") (Get-Content $answers) -SyncWindow 0
$differences | Out-String | Write-Host
Assert (-not $differences) 'a procedure of the script hears the same as with Inno Setup'

if ($Library) {
    Write-Host '== calling conventions'
    & $Compiler /Q "/DLibrary=$Library" "/O$Output" "$PSScriptRoot\abi.iss"
    Assert ($LASTEXITCODE -eq 0) 'the script with the DLL compiles'
    $answers = "$Output\abi.txt"
    $process = Start-Process "$Output\abi-setup.exe" @("/OUT=`"$answers`"", "/LOG=`"$Output\abi.log`"", '/SUPPRESSMSGBOXES') -PassThru
    $null = $process.WaitForExit(60000)
    $differences = Compare-Object (Get-Content "$PSScriptRoot\abi.txt") (Get-Content $answers) -SyncWindow 0
    $differences | Out-String | Write-Host
    Assert (-not $differences) 'a 32-bit DLL and the script call each other as with Inno Setup'
}

Write-Host '== global assembly cache'
$library = "$Output\NshSetupSmoke.dll"
$blob = [Security.Cryptography.RSACryptoServiceProvider]::new(2048).ExportCspBlob($true)
# The compiler wants a key for signatures (0x2400), and not one for the exchange of keys (0xa400).
$blob[5] = 0x24
[IO.File]::WriteAllBytes("$Output\key.snk", $blob)
Set-Content "$Output\smoke.cs" 'public class Smoke {}'
& "$env:windir\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /target:library "/keyfile:$Output\key.snk" "/out:$library" "$Output\smoke.cs"
Assert ($LASTEXITCODE -eq 0) 'the assembly compiles'
# Without the processor, Fusion does not find the assembly when it has to leave.
$name = [Reflection.AssemblyName]::GetAssemblyName($library).FullName + ', ProcessorArchitecture=MSIL'
& $Compiler /Q "/DArchitecture=$Architecture" "/O$Output" "/DLibrary=$library" "/DStrongName=$name" "$PSScriptRoot\assembly.iss"
Assert ($LASTEXITCODE -eq 0) 'the script with the assembly compiles'
$cached = "$env:windir\Microsoft.NET\assembly\GAC_MSIL\NshSetupSmoke"
$log = "$Output\assembly.log"
Wait-Program (Start-Program "$Output\assembly-setup.exe" @('/VERYSILENT', '/SUPPRESSMSGBOXES') $log) 'Setup' $log
Assert (Test-Path "$cached\*\NshSetupSmoke.dll") 'the assembly is in the cache'
$log = "$Output\assembly-uninstall.log"
Wait-Program (Start-Program "$env:ProgramFiles\Smoke Assembly\unins000.exe" @('/VERYSILENT', '/SUPPRESSMSGBOXES') $log) 'the uninstaller' $log
for ($i = 0; $i -lt 50 -and (Test-Path "$cached\*\NshSetupSmoke.dll"); $i++) { Start-Sleep -Milliseconds 200 }
if (Test-Path $cached) { Get-ChildItem -Recurse $cached | Write-Host; Select-String 'GAC' $log | Write-Host }
Assert (-not (Test-Path "$cached\*\NshSetupSmoke.dll")) 'the assembly is not in the cache any more'
