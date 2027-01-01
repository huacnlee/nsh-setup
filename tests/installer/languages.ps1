# Compiles languages.iss, and installs and uninstalls it with its windows in each of -Languages. Pictures of the pages go
# to -Pictures, so that someone can look at the texts.
param(
    [Parameter(Mandatory)] [string] $Compiler,
    [Parameter(Mandatory)] [string] $Output,
    [string[]] $Languages = @('English', 'Arabic', 'Hindi', 'Indonesian', 'Persian', 'Vietnamese'),
    [string] $Pictures = "$Output\pictures"
)
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force $Output, $Pictures | Out-Null
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Drawing
$element = [Windows.Automation.AutomationElement]

# The window on top of those of Setup, or nothing within a minute or once Setup has ended.
function Find-Window($process) {
    $condition = New-Object Windows.Automation.PropertyCondition($element::ClassNameProperty, 'NshWindow')
    for ($i = 0; $i -lt 300 -and -not $process.HasExited; $i++) {
        $window = $element::RootElement.FindFirst('Children', $condition)
        if ($window -and -not $window.Current.IsOffscreen) { return $window }
        Start-Sleep -Milliseconds 200
    }
}

function Find-Control($window, [string] $id) {
    $condition = New-Object Windows.Automation.PropertyCondition($element::AutomationIdProperty, $id)
    $window.FindFirst('Descendants', $condition)
}

function Push-Button($window, [string] $id) {
    (Find-Control $window $id).GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
}

function Save-Picture($window, [string] $name) {
    $area = $window.Current.BoundingRectangle
    $picture = New-Object Drawing.Bitmap ([int] $area.Width), ([int] $area.Height)
    $graphics = [Drawing.Graphics]::FromImage($picture)
    $graphics.CopyFromScreen([int] $area.X, [int] $area.Y, 0, 0, $picture.Size)
    $picture.Save("$Pictures\$name.png")
    $graphics.Dispose()
    $picture.Dispose()
}

& $Compiler /Q "/O$Output" "$PSScriptRoot\languages.iss"
if ($LASTEXITCODE -ne 0) { throw 'The script does not compile.' }
$setup = "$Output\languages-setup.exe"

$process = Start-Process $setup -PassThru
$window = Find-Window $process
if (-not $window) { throw 'The dialog for the language does not open.' }
Start-Sleep -Seconds 1
Save-Picture $window 'dialog'
Push-Button $window 'CancelButton'
if (-not $process.WaitForExit(30000)) { throw 'Setup does not end after Cancel.' }

foreach ($language in $Languages) {
    $log = "$Output\$language.log"
    $process = Start-Process $setup "/LANG=$language", "/LOG=`"$log`"" -PassThru
    $null = $process.Handle
    $last = ''
    for ($page = 1; $page -le 15 -and -not $process.HasExited; $page++) {
        $window = Find-Window $process
        if (-not $window) { break }
        Start-Sleep -Milliseconds 900
        try {
            $accept = Find-Control $window 'LicenseAcceptedRadio'
            if ($accept) {
                $accept.GetCurrentPattern([Windows.Automation.SelectionItemPattern]::Pattern).Select()
                Start-Sleep -Milliseconds 300
            }
            Save-Picture $window ('{0}-{1:d2}' -f $language, $page)
            if (Find-Control $window 'DirBrowseButton') {
                Push-Button $window 'DirBrowseButton'
                Start-Sleep -Seconds 1
                $folders = Find-Window $process
                Save-Picture $folders "$language-folders"
                Push-Button $folders 'CancelButton'
                Start-Sleep -Milliseconds 500
            }
            Push-Button $window 'NextButton'
            $last = $window.Current.Name
        }
        # The page of the progress has no such button to press, and the window goes at the end.
        catch { Write-Host "$language, page ${page}: $($_.Exception.Message)" }
    }
    if (-not $process.WaitForExit(60000)) {
        Get-Content $log -Tail 40 | Write-Host
        $process.Kill($true)
        throw "Setup does not end in $language."
    }
    if ($process.ExitCode -ne 0) { throw "Setup returns $($process.ExitCode) in $language." }
    $uninstaller = "$env:LOCALAPPDATA\Programs\Language Test\unins000.exe"
    Start-Process $uninstaller '/VERYSILENT', '/SUPPRESSMSGBOXES' -Wait
    for ($i = 0; $i -lt 100 -and (Test-Path $uninstaller); $i++) { Start-Sleep -Milliseconds 100 }
    Write-Host "ok: $language, `"$last`""
}
