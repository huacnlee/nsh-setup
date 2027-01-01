# Installs with the windows of an installer, as a user does, and fails when something is wrong: no window comes, a
# message box opens, the progress goes back, or Setup does not end well. Run it before you publish an installer:
#
#   Test-Setup.ps1 my-app-setup.exe
#   Test-Setup.ps1 my-app-setup.exe -OpenOnly
#
# It presses the buttons without the mouse and the keyboard, and works in every language. It installs the app for real,
# and does not start it. -OpenOnly only looks for the window, and installs nothing.
param(
    [Parameter(Mandatory)] [string] $Setup,
    # Ends Setup once its window is there.
    [switch] $OpenOnly,
    # More parameters for Setup, such as /LANG=english.
    [string[]] $Arguments = @(),
    # Where the log of Setup goes.
    [string] $Log = (Join-Path ([IO.Path]::GetTempPath()) "test-setup-$PID.log"),
    # How long the first window may take, and then each step.
    [int] $Seconds = 60
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$element = [Windows.Automation.AutomationElement]
$setupPath = (Resolve-Path -LiteralPath $Setup).ProviderPath

# The process that was started, and those that it started. Setup runs in a copy of itself.
function Get-Tree([int] $Root) {
    $all = @(Get-CimInstance Win32_Process -Property ProcessId, ParentProcessId)
    $ids = @($Root)
    do {
        $count = $ids.Count
        $ids += @($all | Where-Object { $ids -contains $_.ParentProcessId -and $ids -notcontains $_.ProcessId } |
                ForEach-Object { [int] $_.ProcessId })
    } while ($ids.Count -gt $count)
    $ids
}

function Get-Windows([int[]] $Ids) {
    foreach ($id in $Ids) {
        $condition = New-Object Windows.Automation.PropertyCondition($element::ProcessIdProperty, $id)
        foreach ($window in $element::RootElement.FindAll('Children', $condition)) {
            if (-not $window.Current.IsOffscreen) { $window }
        }
    }
}

function Find-Control($Window, [string] $Id) {
    $condition = New-Object Windows.Automation.PropertyCondition($element::AutomationIdProperty, $Id)
    $Window.FindFirst('Descendants', $condition)
}

function Get-Pattern($Control, $Type) {
    $pattern = $null
    if ($Control -and $Control.TryGetCurrentPattern($Type::Pattern, [ref] $pattern)) { $pattern }
}

$process = Start-Process -FilePath $setupPath -ArgumentList ($Arguments + "/LOG=`"$Log`"") -PassThru
# Without this, the exit code is not kept.
$null = $process.Handle
$isOver = $false
try {
    $deadline = (Get-Date).AddSeconds($Seconds)
    $wasSeen = $false
    $last = ''
    $done = 0.0
    while (-not $process.HasExited) {
        if ((Get-Date) -gt $deadline) {
            if ($wasSeen) { throw "Setup does not go on after `"$last`"." }
            throw "Setup shows no window within $Seconds seconds."
        }
        Start-Sleep -Milliseconds 50
        try {
            foreach ($window in @(Get-Windows (Get-Tree $process.Id))) {
                # A box of Windows is an error, or a question that a good installer does not have.
                if ($window.Current.ClassName -eq '#32770') {
                    $texts = $window.FindAll('Descendants', [Windows.Automation.Condition]::TrueCondition)
                    throw [InvalidOperationException] "Setup shows a box: $(($texts | ForEach-Object { $_.Current.Name }) -join ' | ')"
                }
                if ($window.Current.ClassName -ne 'NshWindow') { continue }
                if (-not $wasSeen) { Write-Host "ok: the window `"$($window.Current.Name)`" is there" }
                $wasSeen = $true
                if ($OpenOnly) { $isOver = $true; return }

                $progress = Get-Pattern (Find-Control $window 'ProgressGauge') ([Windows.Automation.RangeValuePattern])
                if ($progress) {
                    $value = $progress.Current.Value
                    if ($value -lt $done) { throw [InvalidOperationException] "The progress goes back from $done to $value." }
                    if ($value -gt $done) { $deadline = (Get-Date).AddSeconds($Seconds) }
                    $done = $value
                }
                $accept = Get-Pattern (Find-Control $window 'LicenseAcceptedRadio') ([Windows.Automation.SelectionItemPattern])
                if ($accept -and -not $accept.Current.IsSelected) { $accept.Select(); continue }
                # The programs of the last page would start.
                for ($i = 0; $item = Find-Control $window "RunList-$i"; $i++) {
                    $box = Get-Pattern $item ([Windows.Automation.TogglePattern])
                    if ($box -and $box.Current.ToggleState -eq 'On') { $box.Toggle(); Start-Sleep -Milliseconds 300 }
                    if ($box -and $box.Current.ToggleState -eq 'On') {
                        throw [InvalidOperationException] "`"$($item.Current.Name)`" cannot be turned off."
                    }
                }
                foreach ($id in 'NextButton', 'OKButton') {
                    $button = Find-Control $window $id
                    $press = Get-Pattern $button ([Windows.Automation.InvokePattern])
                    if (-not $press -or -not $button.Current.IsEnabled) { continue }
                    $page = Find-Control $window 'PageNameLabel'
                    $last = if ($page) { $page.Current.Name } else { $window.Current.Name }
                    Write-Host "ok: $last > $($button.Current.Name)"
                    $press.Invoke()
                    $deadline = (Get-Date).AddSeconds($Seconds)
                    Start-Sleep -Milliseconds 400
                    break
                }
            }
        }
        # A control can go while it is asked.
        catch [Windows.Automation.ElementNotAvailableException], [Windows.Automation.ElementNotEnabledException],
            [Runtime.InteropServices.COMException] { continue }
    }
    $isOver = $true
    if ($process.ExitCode -ne 0) { throw "Setup ends with exit code $($process.ExitCode)." }
    if (-not $wasSeen) { throw 'Setup ends without a window.' }
    Write-Host 'ok: the app is installed'
}
catch {
    if (Test-Path -LiteralPath $Log) { Get-Content -LiteralPath $Log -Tail 40 | Write-Host }
    throw
}
finally {
    if (-not $isOver -or $OpenOnly) {
        foreach ($id in Get-Tree $process.Id) { Stop-Process -Id $id -Force -ErrorAction SilentlyContinue }
    }
}
