# Opens the setup windows of the MSI and of setup.exe in every language, goes through
# the pages as a keyboard or screen reader user would (UI Automation), checks that
# the texts are those of packaging/windows/loc, keeps a picture of each page, and
# cancels: nothing is installed.
#
#   pwsh packaging\windows\open-setup.ps1 -Msi target\easime-0.1.0-x64.msi -Setup target\easime-setup-0.1.0-x64.exe
param(
    [Parameter(Mandatory)][string]$Msi,
    [Parameter(Mandatory)][string]$Setup,
    [string]$Out = "shots-setup",
    # Also write the pictures to the output, as base64 between "PICTURE" lines: for
    # someone who can read the log of the CI but not download its files.
    [switch]$Print
)

$ErrorActionPreference = "Stop"
$Msi = (Resolve-Path $Msi).Path
$Setup = (Resolve-Path $Setup).Path
New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
Add-Type -AssemblyName System.Drawing, UIAutomationClient, UIAutomationTypes
Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class SetupWindow {
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr window);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr window, uint message, IntPtr a, IntPtr b);
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string type, string title);
}
"@
[SetupWindow]::SetProcessDPIAware() | Out-Null
$automation = [System.Windows.Automation.AutomationElement]
$scope = [System.Windows.Automation.TreeScope]
$everything = [System.Windows.Automation.Condition]::TrueCondition

function Assert([bool]$condition, [string]$message) {
    if (-not $condition) { throw "FAILED: $message" }
    Write-Host "ok: $message"
}
function Loc([string]$culture, [string]$file, [string]$id) {
    [xml]$texts = Get-Content (Join-Path $PSScriptRoot "loc\$culture\$file.wxl") -Raw -Encoding utf8
    $text = ($texts.WixLocalization.String | Where-Object { $_.Id -eq $id }).Value
    if (-not $text) { throw "loc\$culture\$file.wxl has no $id" }
    $text.Replace("[WixBundleName]", "easime")
}
# What UI Automation calls a control: its text without the "&" of the access key.
function Plain([string]$text) { $text.Replace("&", "") }

# The top-level window with this title (or that one process owns), once it is there.
function Wait-Window([scriptblock]$is, [string]$what) {
    $deadline = (Get-Date).AddSeconds(60)
    do {
        Start-Sleep -Milliseconds 400
        foreach ($window in $automation::RootElement.FindAll($scope::Children, $everything)) {
            try { if (& $is $window.Current) { return $window } } catch { }
        }
    } until ((Get-Date) -gt $deadline)
    if ($process) {
        foreach ($window in $automation::RootElement.FindAll($scope::Children, $everything)) {
            try { if ($window.Current.ProcessId -eq $process.Id) { Write-Host "its window '$($window.Current.ClassName)' has: $((Controls $window | ForEach-Object { "$($_.Current.ControlType.ProgrammaticName):$($_.Current.Name)" }) -join ' | ')"; Picture $window "not-found" } } catch { }
        }
    }
    $titles = @($automation::RootElement.FindAll($scope::Children, $everything) | ForEach-Object { try { "'$($_.Current.Name)'" } catch { } })
    throw "FAILED: no window: $what (there are $($titles -join ', '))"
}
function Controls($window) { @($window.FindAll($scope::Descendants, $everything)) }
function Names($window) { @(Controls $window | ForEach-Object { try { $_.Current.Name } catch { } } | Where-Object { $_ }) }
function Press($window, [string]$pattern) {
    $button = Controls $window | Where-Object { $_.Current.ControlType -eq [System.Windows.Automation.ControlType]::Button -and $_.Current.IsEnabled -and (Plain $_.Current.Name) -match $pattern } | Select-Object -First 1
    if (-not $button) { throw "FAILED: no button $pattern in: $((Names $window) -join ' | ')" }
    $button.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
}
function Picture($window, [string]$name) {
    [SetupWindow]::SetForegroundWindow([IntPtr]$window.Current.NativeWindowHandle) | Out-Null
    Start-Sleep -Milliseconds 900
    $box = $window.Current.BoundingRectangle
    $picture = New-Object System.Drawing.Bitmap ([int]$box.Width), ([int]$box.Height)
    $graphics = [System.Drawing.Graphics]::FromImage($picture)
    $graphics.CopyFromScreen([int]$box.X, [int]$box.Y, 0, 0, $picture.Size)
    $file = Join-Path $Out "$name.png"
    $picture.Save($file)
    $graphics.Dispose()
    $picture.Dispose()
    if ($Print) {
        Write-Host "PICTURE $name"
        [Convert]::ToBase64String([IO.File]::ReadAllBytes($file)) -split "(.{4000})" | Where-Object { $_ } | ForEach-Object { Write-Host $_ }
        Write-Host "END PICTURE"
    }
}

$cultures = [ordered]@{ "en-US" = 1033; "ko-KR" = 1042; "ja-JP" = 1041; "zh-TW" = 1028; "zh-CN" = 2052 }
foreach ($culture in $cultures.Keys) {
    $id = $cultures[$culture]

    # setup.exe: one page (license, install, cancel).
    $process = Start-Process $Setup -ArgumentList "/lang", "$id" -PassThru
    $caption = Loc $culture "setup" "Caption"
    $window = Wait-Window { param($w) $w.Name -eq $caption } "setup.exe in $culture ('$caption')"
    Start-Sleep -Seconds 1
    $names = @(Names $window | ForEach-Object { Plain $_ })
    Write-Host "setup.exe in $culture`: $($names -join ' | ')"
    foreach ($text in "InstallAcceptCheckbox", "InstallInstallButton", "InstallCancelButton") {
        Assert ($names -contains (Plain (Loc $culture "setup" $text))) "setup.exe in $culture shows $text"
    }
    Assert ($names -notcontains (Plain (Loc $culture "setup" "InstallOptionsButton"))) "and no Options button"
    Picture $window "setup-$culture"
    $closeWindow = 0x10
    [SetupWindow]::PostMessage([IntPtr]$window.Current.NativeWindowHandle, $closeWindow, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
    # It asks whether to cancel, in a message box.
    $deadline = (Get-Date).AddSeconds(30)
    do {
        Start-Sleep -Milliseconds 300
        $box = [SetupWindow]::FindWindow("#32770", $caption)
    } until ($box -ne [IntPtr]::Zero -or (Get-Date) -gt $deadline)
    Assert ($box -ne [IntPtr]::Zero) "setup.exe asks before it closes"
    $question = $automation::FromHandle($box)
    $names = @(Names $question)
    Assert ($names -contains (Loc $culture "setup" "ConfirmCancelMessage")) "in $culture`: $($names -join ' | ')"
    Picture $question "setup-$culture-cancel"
    $command = 0x111
    $yes = 6
    [SetupWindow]::PostMessage($box, $command, [IntPtr]$yes, [IntPtr]::Zero) | Out-Null
    Assert ($process.WaitForExit(30000)) "setup.exe closes with its window"

    # The MSI: welcome, license, features, ready to install; then cancel.
    $arguments = @("/i", "`"$Msi`"")
    if ($id -ne 1033) { $arguments += "TRANSFORMS=:$id" }
    $process = Start-Process msiexec.exe -ArgumentList $arguments -PassThru
    $next = '^(Next|.*\(N\))$'
    # Each page is a window of its own, and one that prepares the setup comes first:
    # wait for what only the page in question has.
    $keyboard = Loc $culture "msi" "KeyboardTitle"
    $find = {
        param($w)
        if ($w.ProcessId -ne $process.Id -or $w.ClassName -ne "MsiDialogCloseClass") { return $false }
        $controls = @(Controls $automation::FromHandle([IntPtr]$w.NativeWindowHandle) | ForEach-Object { $_.Current })
        $buttons = @($controls | Where-Object { $_.ControlType -eq [System.Windows.Automation.ControlType]::Button })
        $nextButton = @($buttons | Where-Object { (Plain $_.Name) -match $next })
        switch ($name) {
            "welcome" { return $nextButton.Count -gt 0 -and $nextButton[0].IsEnabled }
            "license" { return @($controls | Where-Object { $_.ControlType -eq [System.Windows.Automation.ControlType]::CheckBox }).Count -gt 0 }
            "features" { return @($controls | Where-Object { $_.Name -eq $keyboard }).Count -gt 0 }
            "ready" { return $nextButton.Count -eq 0 -and @($buttons | Where-Object { $_.IsEnabled }).Count -ge 3 }
        }
    }
    $page = 0
    foreach ($name in "welcome", "license", "features", "ready") {
        $page++
        $window = Wait-Window $find "the MSI in $culture, $name"
        Start-Sleep -Milliseconds 700
        $names = @(Names $window)
        Write-Host "the MSI in $culture, $name`: $(($names -join ' | ') -replace '\s+', ' ')"
        if ($name -eq "features") {
            foreach ($text in "KeyboardTitle", "JapaneseTitle", "ChineseTitle", "PathTitle") {
                Assert ($names -contains (Loc $culture "msi" $text)) "the features in $culture have $text"
            }
        }
        if ($name -eq "license") {
            $accept = Controls $window | Where-Object { $_.Current.ControlType -eq [System.Windows.Automation.ControlType]::CheckBox } | Select-Object -First 1
            $accept.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern).Toggle()
            Start-Sleep -Milliseconds 500
        }
        Picture $window "msi-$culture-$page-$name"
        if ($name -ne "ready") { Press $window $next; Start-Sleep -Seconds 1 }
    }
    Stop-Process -Id $process.Id -Force
    $process.WaitForExit()
}
Assert (-not (Test-Path (Join-Path $env:ProgramFiles "easime"))) "nothing was installed"
Write-Host "the setup windows opened in every language"
