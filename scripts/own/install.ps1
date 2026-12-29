# Puts this fork's ArdiaApp.dll into an installed Ardia, or takes it out again.
#   install.ps1              put it in (the original stays beside it as ArdiaApp.stock.dll)
#   install.ps1 -Remove      put the original back
# Only the app part changes. The browser engine, your profile, tabs and passwords are not touched.
param([switch]$Remove, [string]$Folder = "$env:LOCALAPPDATA\Programs\Ardia")
$ErrorActionPreference = "Stop"
$fits = "0.2.53"
$dll = Join-Path $Folder "ArdiaApp.dll"; $stock = Join-Path $Folder "ArdiaApp.stock.dll"; $mark = Join-Path $Folder "own-build.txt"; $part = Join-Path $Folder "ArdiaApp.part"

function Stop-With($text) { Write-Host $text -ForegroundColor Yellow; exit 1 }
if (-not (Test-Path $dll)) { Stop-With "Ardia isn't installed in $Folder. Get it from https://ardia.dev/downloads/ first." }
$open = Get-Process Ardia -ErrorAction SilentlyContinue | Where-Object { $_.Path -and $_.Path.StartsWith($Folder, "OrdinalIgnoreCase") }
if ($open) { Stop-With "Ardia is open. Close it and run this again." }
# The mark holds the size of the file we put in. After an Ardia update the file is a stock one again.
$ours = (Test-Path $mark) -and ((Get-Content $mark -TotalCount 1).Split(" ")[0] -eq "$((Get-Item $dll).Length)")

if ($Remove) {
  if (-not $ours) { Stop-With "This Ardia is the original already." }
  Copy-Item $stock $part -Force; Move-Item $part $dll -Force; Remove-Item $mark
  Write-Host "The original Ardia is back." -ForegroundColor Green; exit 0
}
$have = (Get-Content (Join-Path $Folder "Ardia.build.json") -Raw | ConvertFrom-Json)
if ($have.version -ne $fits -or $have.cpu -ne "x64") { Stop-With "This build fits Ardia $fits for x64 only. You have $($have.version) for $($have.cpu)." }
$new = Join-Path $PSScriptRoot "ArdiaApp.dll"
if (-not (Test-Path $new)) { Stop-With "ArdiaApp.dll isn't beside this script. Unpack the whole zip first." }
if (-not $ours) { Copy-Item $dll $stock -Force }
Copy-Item $new $part -Force; Move-Item $part $dll -Force
Set-Content $mark "$((Get-Item $dll).Length) $fits" -NoNewline
Write-Host "Done. Open Ardia. To go back, run Remove.cmd." -ForegroundColor Green
