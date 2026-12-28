# Installs the pet on Windows the way desktop/README.md says, and starts it. As install.sh does on the other systems,
# also in that it runs only where `CI` is set.
#
#   desktop/tests/install.ps1 DIR
param([Parameter(Mandatory)][string]$Dist)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true

if (-not $env:CI) { throw 'This replaces your own pet. On a machine where that does no harm, set CI=1' }
$Dist = (Resolve-Path $Dist).Path
$archive = Get-ChildItem $Dist 'buddy-desktop-*-windows-msvc.zip'
$released = $archive.Name -replace '^buddy-desktop-([0-9.]+)-.*', '$1'
$readme = Get-Content -Raw "$PSScriptRoot/../README.md"
if ($readme -notmatch '(?s)```powershell\r?\n(.*?)```') { throw 'The README has no commands for Windows' }
$written = $Matches[1]
Write-Output '== The commands of the README' $written

$repository = (Select-String '^repository = "(.*)"' "$PSScriptRoot/../../Cargo.toml").Matches[0].Groups[1].Value
$address = "`"$repository/releases/download/v`$version`""
if (-not $written.Contains($address)) { throw "The address of the README is not $address" }
$here = 'file:///' + $Dist.Replace('\', '/')
$commands = $written.Replace($address, "'$here'") -replace "(?m)^( *)\`$version = .*", "`$1`$version = '$released'"
$work = New-Item -ItemType Directory (Join-Path ([IO.Path]::GetTempPath()) ([Guid]::NewGuid()))
Set-Content "$work/install.ps1" $commands

# In the PowerShell that each Windows has, which is not the one that runs this.
Push-Location $work
powershell.exe -NoProfile -ExecutionPolicy Bypass -File install.ps1
Pop-Location

$pet = "$env:LOCALAPPDATA\Programs\buddy-desktop\buddy-desktop.exe"
$buddy = "$HOME\.local\bin\buddy.exe"
if ((& $buddy --version) -ne "buddy $released") { throw 'buddy has another version' }
$product = (Get-Item $pet).VersionInfo.ProductVersion
if ($product -ne $released) { throw "The pet is $product and not $released" }
if (Get-Item $pet -Stream Zone.Identifier -ErrorAction Ignore) { throw 'The download got the mark of the web' }
foreach ($i in 1..60) {
    $running = Get-CimInstance Win32_Process -Filter "Name = 'buddy-desktop.exe'" | Where-Object ExecutablePath -eq $pet
    $stream = $running | ForEach-Object { Get-CimInstance Win32_Process -Filter "ParentProcessId = $($_.ProcessId)" } |
        Where-Object ExecutablePath -eq $buddy
    if ($stream -and $stream.CommandLine -match 'frames') {
        Stop-Process -Id $running.ProcessId
        Write-Output 'The pet runs, and reads what buddy tells. It has these folders:'
        Get-ChildItem $env:APPDATA, $env:LOCALAPPDATA -Filter 'com.github.jinyangwang27.buddy*' | ForEach-Object FullName
        exit 0
    }
    Start-Sleep 1
}
Get-CimInstance Win32_Process | Where-Object Name -like 'buddy*' | Format-List Name, CommandLine
throw 'The pet does not run, or has no buddy'
