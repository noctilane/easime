# Builds the Windows installer: <OutDir>\easime-<version>-x64.msi (default target\),
# and setup.exe around it: <OutDir>\easime-setup-<version>-x64.exe (bundle.wxs),
# which also fetches Microsoft's Windows App Runtime when a PC lacks it.
#
# Needs the Rust toolchain and WiX 5 (`dotnet tool install --global wix --version 5.0.2`);
# the WiX extensions it uses (UI, BootstrapperApplications, Util) are downloaded
# by this script.
# Run from anywhere on Windows: pwsh packaging\windows\build.ps1 [-Version 0.1.0]
#
# The installer holds the text service (a 64-bit DLL and a 32-bit one, for 32-bit programs;
# the 32-bit target is added with `rustup target add i686-pc-windows-msvc`), registers it with Windows,
# switches easime on for the installing user, and has the settings app, the
# Japanese and Chinese dictionaries, the terminal demo and the licenses; see
# packaging\windows\easime.wxs.
#
# Both files are in Korean, English, Japanese, Traditional and Simplified Chinese
# and pick the language Windows is shown in ($languages below; texts in loc\).
param(
    # The MSI version. Defaults to the version of the easime-cli crate. It must
    # be numeric (major.minor.build), so a pre-release tag needs a number here.
    [string]$Version,
    # Where the .msi goes (relative paths are relative to the repository).
    [string]$OutDir = "target",
    # The folder with the dictionaries to install. Build them first, in Git's bash:
    #   sh scripts/build-dictionary.sh all
    [string]$Dictionaries = "target\dictionary"
)

$ErrorActionPreference = "Stop"
$root = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path
Set-Location $root

if (-not $Version) {
    $metadata = cargo metadata --no-deps --format-version 1 | ConvertFrom-Json
    $Version = ($metadata.packages | Where-Object { $_.name -eq "easime-cli" }).version
}
if ($Version -notmatch '^\d+\.\d+\.\d+$') {
    throw "MSI versions are numeric (major.minor.build); got '$Version'"
}

# The terminal demo, and the text service. The text service is a DLL inside other
# programs, so it is built with panics that unwind (and are caught at its entry
# points) instead of killing the program: the `dll` profile, see Cargo.toml.
cargo build --release --locked -p easime-cli
if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }
cargo build --profile dll --locked -p frontend-tsf
if ($LASTEXITCODE -ne 0) { throw "cargo build of the text service failed" }
$tsfDll = Join-Path $root "target\dll\frontend_tsf.dll"
if (-not (Test-Path $tsfDll)) { throw "frontend_tsf.dll was not built" }
# The same DLL for 32-bit programs (a 32-bit program cannot load a 64-bit DLL).
cargo build --profile dll --locked -p frontend-tsf --target i686-pc-windows-msvc
if ($LASTEXITCODE -ne 0) { throw "cargo build of the 32-bit text service failed (rustup target add i686-pc-windows-msvc)" }
$tsfDll32 = Join-Path $root "target\i686-pc-windows-msvc\dll\frontend_tsf.dll"
if (-not (Test-Path $tsfDll32)) { throw "the 32-bit frontend_tsf.dll was not built" }

# The settings app (WinUI 3), its own cargo project. It runs on the Windows App
# Runtime installed from Microsoft, which the installer does not carry.
cargo build --release --locked --manifest-path settings\windows\Cargo.toml
if ($LASTEXITCODE -ne 0) { throw "cargo build of the settings app failed" }
$settingsExe = Join-Path $root "settings\windows\target\release\easime-settings.exe"
if (-not (Test-Path $settingsExe)) { throw "easime-settings.exe was not built" }

if (-not [System.IO.Path]::IsPathRooted($Dictionaries)) { $Dictionaries = Join-Path $root $Dictionaries }
foreach ($file in "mozc.bin", "chinese-simplified.pinyin", "chinese-traditional.pinyin") {
    if (-not (Test-Path (Join-Path $Dictionaries $file))) {
        throw "the dictionary $file is missing in $Dictionaries; build it with: sh scripts/build-dictionary.sh all"
    }
}

$wix = Join-Path $env:USERPROFILE ".dotnet\tools\wix.exe"
if (-not (Test-Path $wix)) { $wix = "wix" }

# The setup window (WixUI), and the bundle's window and searches
# (BootstrapperApplications, Util), are
# extensions of WiX. They are taken from NuGet at the version of WiX itself and
# passed by path, rather than through `wix extension add`, whose global cache
# once claimed Bal was there when it was not and once hung the CI.
$wixVersion = ((& $wix --version) -split '\+')[0].Trim()
$extensions = Join-Path $root "target\wix-extensions"
# (The bootstrapper extension is called BootstrapperApplications since WiX 5;
# its old name, Bal, ships a DLL by the new name, which -ext Bal does not find.)
function Get-WixExtension([string]$name) {
    $folder = Join-Path $extensions "$name.$wixVersion"
    $dll = Join-Path $folder "wixext5\$name.dll"
    if (-not (Test-Path $dll)) {
        New-Item -ItemType Directory -Force $folder | Out-Null
        $package = Join-Path $extensions "$name.$wixVersion.nupkg"
        Write-Host "$(Get-Date -Format HH:mm:ss) downloading the WiX extension $name $wixVersion"
        Invoke-WebRequest -Uri "https://www.nuget.org/api/v2/package/$name/$wixVersion" -OutFile $package -TimeoutSec 300
        Expand-Archive -Path $package -DestinationPath $folder -Force
        if (-not (Test-Path $dll)) {
            Get-ChildItem $folder -Recurse -Filter *.dll | ForEach-Object { Write-Host "  $($_.FullName)" }
            throw "the WiX extension $name $wixVersion has no $dll"
        }
    }
    return $dll
}
$uiExtension = Get-WixExtension "WixToolset.UI.wixext"
$balExtension = Get-WixExtension "WixToolset.BootstrapperApplications.wixext"
$utilExtension = Get-WixExtension "WixToolset.Util.wixext"

if (-not [System.IO.Path]::IsPathRooted($OutDir)) { $OutDir = Join-Path $root $OutDir }
New-Item -ItemType Directory -Force $OutDir | Out-Null
$out = Join-Path $OutDir "easime-$Version-x64.msi"
$binaries = Join-Path $root "target\release"
$source = Join-Path $root "packaging\windows\easime.wxs"

# The languages of both setup windows: the language id Windows uses, the culture
# WiX calls it by (the folder in loc\), and the font of the license page with its
# character set. English comes first: it is the language of the MSI itself, and
# what a PC in any other language gets.
$languages = @(
    @{ Id = 1033; Culture = "en-US"; Font = "Segoe UI"; Charset = 0 }
    @{ Id = 1042; Culture = "ko-KR"; Font = "Malgun Gothic"; Charset = 129 }
    @{ Id = 1041; Culture = "ja-JP"; Font = "Yu Gothic UI"; Charset = 128 }
    @{ Id = 1028; Culture = "zh-TW"; Font = "Microsoft JhengHei UI"; Charset = 136 }
    @{ Id = 2052; Culture = "zh-CN"; Font = "Microsoft YaHei UI"; Charset = 134 }
)
$loc = Join-Path $root "packaging\windows\loc"

# The license page: an introduction in the language of the window, then the text
# of LICENSE-MIT, which is the license and stays as it is. RTF is ASCII; anything
# else is written as its UTF-16 number.
function ConvertTo-Rtf([string]$text) {
    $rtf = [System.Text.StringBuilder]::new()
    foreach ($char in $text.ToCharArray()) {
        $code = [int]$char
        if ("\{}".Contains($char)) { [void]$rtf.Append("\$char") }
        elseif ($code -lt 128) { [void]$rtf.Append($char) }
        else { [void]$rtf.Append("\u$(if ($code -gt 32767) { $code - 65536 } else { $code })?") }
    }
    return $rtf.ToString()
}
$work = Join-Path $OutDir "wix-$Version"
$licenses = Join-Path $work "licenses"
New-Item -ItemType Directory -Force $licenses | Out-Null
$mit = ((Get-Content (Join-Path $root "LICENSE-MIT") -Raw) -replace "`r", "").Trim() -split "\n\s*\n" | ForEach-Object { $_ -replace "\s*\n\s*", " " }
foreach ($language in $languages) {
    [xml]$texts = Get-Content (Join-Path $loc "$($language.Culture)\msi.wxl") -Raw -Encoding utf8
    $intro = ($texts.WixLocalization.String | Where-Object { $_.Id -eq "LicenseIntro" }).Value
    if (-not $intro) { throw "loc\$($language.Culture)\msi.wxl has no LicenseIntro" }
    $body = @("{\b easime}\par", "$(ConvertTo-Rtf $intro)\par", "\par", "{\b The MIT license}\par")
    $body += $mit | ForEach-Object { "$(ConvertTo-Rtf $_)\par\par" }
    $rtf = "{\rtf1\ansi\deff0{\fonttbl{\f0\fnil\fcharset$($language.Charset) $($language.Font);}}\fs20`r`n$($body -join "`r`n")`r`n}`r`n"
    [System.IO.File]::WriteAllText((Join-Path $licenses "$($language.Id).rtf"), $rtf, [System.Text.Encoding]::ASCII)
}
Copy-Item (Join-Path $licenses "1033.rtf") (Join-Path $licenses "license.rtf") -Force

# The MSI, once per language with the same product code (and the same cabinet: the
# files are compressed once). The others then go into the English one.
$productCode = "{$([guid]::NewGuid().ToString().ToUpper())}"
$cabinets = Join-Path $work "cabinets-$productCode"
foreach ($language in $languages) {
    $target = if ($language.Id -eq 1033) { $out } else { Join-Path $work "$($language.Id).msi" }
    Write-Host "$(Get-Date -Format HH:mm:ss) building $target ($($language.Culture))"
    & $wix build -arch x64 -ext $uiExtension -culture $language.Culture -loc (Join-Path $loc "$($language.Culture)\msi.wxl") -cc $cabinets -pdbtype none -d "ProductCode=$productCode" -d "License=$(Join-Path $licenses "$($language.Id).rtf")" -d "Version=$Version" -d "Binaries=$binaries" -d "TsfDll=$tsfDll" -d "TsfDll32=$tsfDll32" -d "Dictionaries=$Dictionaries" -d "SettingsExe=$settingsExe" -d "Root=$root" -o $target $source
    if ($LASTEXITCODE -ne 0) { throw "wix build failed ($($language.Culture))" }
}
# In a process of its own: Windows Installer's objects keep the files open until it ends.
$others = ($languages | Where-Object { $_.Id -ne 1033 } | ForEach-Object { $_.Id }) -join ","
& (Get-Process -Id $PID).Path -NoProfile -File (Join-Path $root "packaging\windows\embed-languages.ps1") -Msi $out -Folder $work -Languages $others
if ($LASTEXITCODE -ne 0) { throw "the languages could not be put into the MSI" }
Write-Host "built $out"

$setup = Join-Path $OutDir "easime-setup-$Version-x64.exe"
$bundle = Join-Path $root "packaging\windows\bundle.wxs"
Write-Host "$(Get-Date -Format HH:mm:ss) building $setup"
& $wix build -arch x64 -ext $balExtension -ext $utilExtension -d "Version=$Version" -d "Msi=$out" -d "Licenses=$licenses" -d "Root=$root" -o $setup $bundle
if ($LASTEXITCODE -ne 0) { throw "wix build of setup.exe failed" }
Write-Host "built $setup"
Write-Output $out
