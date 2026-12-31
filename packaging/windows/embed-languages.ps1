# Puts languages into an MSI: for each one, the difference (a transform) between the
# MSI and a build of the same package in that language goes into the MSI, named
# after the language id, and the MSI says it has these languages. Windows
# Installer then applies the one of the user's regional format by itself; to choose:
#   msiexec /i easime-0.1.0-x64.msi TRANSFORMS=:1042
#
#   pwsh packaging\windows\embed-languages.ps1 -Msi easime.msi -Folder <with 1042.msi, ...> -Languages 1042,1041
#
# build.ps1 calls it. It uses Windows Installer's own automation interface.
param(
    [Parameter(Mandatory)][string]$Msi,
    [Parameter(Mandatory)][string]$Folder,
    # Language ids separated by commas (one text: -File passes no arrays).
    [Parameter(Mandatory)][string]$Languages
)

$ErrorActionPreference = "Stop"
$Msi = (Resolve-Path $Msi).Path
$Folder = (Resolve-Path $Folder).Path

# Windows Installer refuses values in the wrapper PowerShell puts around what a
# command or function returned ("Type mismatch"), so they are taken out of it.
function Invoke-Of($object, [string]$name, [string]$kind, [object[]]$arguments) {
    $plain = [object[]]::new($arguments.Count)
    for ($i = 0; $i -lt $arguments.Count; $i++) { $plain[$i] = $arguments[$i].PSObject.BaseObject }
    try {
        $object.GetType().InvokeMember($name, $kind, $null, $object, $plain)
    } catch {
        throw "Windows Installer: $name failed: $($_.Exception.InnerException.Message)"
    }
}
function Call($object, [string]$method, [object[]]$arguments) { Invoke-Of $object $method "InvokeMethod" $arguments }
function Get-Of($object, [string]$property, [object[]]$arguments) { Invoke-Of $object $property "GetProperty" $arguments }
function Set-Of($object, [string]$property, [object[]]$arguments) { Invoke-Of $object $property "SetProperty" $arguments | Out-Null }

$installer = New-Object -ComObject WindowsInstaller.Installer
$readOnly = 0
$transact = 1
# The texts of another language are in another code page than the English ones.
$codePageMayChange = 16

$ids = $Languages -split ","
$database = Call $installer "OpenDatabase" @($Msi, $readOnly)
foreach ($id in $ids) {
    $transform = Join-Path $Folder "$id.mst"
    $translated = Call $installer "OpenDatabase" @((Join-Path $Folder "$id.msi"), $readOnly)
    if (-not (Call $translated "GenerateTransform" @($database, $transform))) { throw "the MSI in $id is no different" }
    Call $translated "CreateTransformSummaryInfo" @($database, $transform, $codePageMayChange, 0) | Out-Null
    [System.Runtime.InteropServices.Marshal]::FinalReleaseComObject($translated) | Out-Null
}
[System.Runtime.InteropServices.Marshal]::FinalReleaseComObject($database) | Out-Null

$database = Call $installer "OpenDatabase" @($Msi, $transact)
$view = Call $database "OpenView" @("SELECT ``Name``,``Data`` FROM _Storages")
Call $view "Execute" @() | Out-Null
foreach ($id in $ids) {
    $record = Call $installer "CreateRecord" @(2)
    Set-Of $record "StringData" @(1, $id)
    Call $record "SetStream" @(2, (Join-Path $Folder "$id.mst")) | Out-Null
    $assign = 3
    Call $view "Modify" @($assign, $record) | Out-Null
    Write-Host "language $id`: $((Get-Item (Join-Path $Folder "$id.mst")).Length) bytes"
}
Call $view "Close" @() | Out-Null
# "Template": the platform, then the languages; the first is the MSI's own.
$summary = Get-Of $database "SummaryInformation" @(1)
$platform = (Get-Of $summary "Property" @(7)) -split ";" | Select-Object -First 1
$template = "$platform;1033,$Languages"
Set-Of $summary "Property" @(7, $template)
Call $summary "Persist" @() | Out-Null
Call $database "Commit" @() | Out-Null
Write-Host "the MSI has the languages $template"
