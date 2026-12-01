# Launch port-system lanes with the stored Mistral key in their environment (never printed), then run launch.sh.
#   powershell -NoProfile -ExecutionPolicy Bypass -File jobs\port-system\launch.ps1 pool shrink queue mutants port-1 ...
param([Parameter(ValueFromRemainingArguments = $true)][string[]]$Lanes)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot '..\..\scripts\common.ps1')
$key = Get-Key mistral
if (-not $key) { throw 'No mistral key stored: run scripts\set-key.ps1 -Provider mistral first.' }
$env:MISTRAL_API_KEY = $key
$bash = 'C:\Program Files\Git\bin\bash.exe'
& $bash (Join-Path $PSScriptRoot 'launch.sh') @Lanes
