# Unified Regression & Contract Gate
# Always runs in --release against isolated CARGO_TARGET_DIR and exits non-zero on any failure.
# Usage: .\tools\gate.ps1 [-Quick] [-IncludeGpu] [-IncludeBot]
param(
    [switch]$Quick,
    [switch]$IncludeGpu,
    [switch]$IncludeBot
)
$ErrorActionPreference = 'Stop'
$Root = Split-Path -Parent $PSScriptRoot
$env:PATH = "D:\rust\cargo\bin;$env:PATH"
$env:RUSTUP_HOME = 'D:\rust\rustup'
$env:CARGO_HOME = 'D:\rust\cargo'
if (-not $env:CARGO_TARGET_DIR) {
    $env:CARGO_TARGET_DIR = 'D:\path-tracing-target\folded-far-field'
}

$manifest = Join-Path $Root 'engine\Cargo.toml'

function Invoke-CargoTest {
    param([string]$Label, [string[]]$CargoArgs)
    Write-Host "`n=== GATE: $Label ===" -ForegroundColor Cyan
    & cargo test --manifest-path $manifest --release @CargoArgs
    if ($LASTEXITCODE -ne 0) {
        throw "GATE FAILED: $Label (exit $LASTEXITCODE)"
    }
}

Invoke-CargoTest 'hyper (10/10 parity + falsifiers)' @('-p', 'hyper')
Invoke-CargoTest 'mind swarm pool + 4D reservations' @('-p', 'mind', '--bin', 'mind')
Invoke-CargoTest 'plan unit tests (lib)' @('-p', 'plan', '--lib')
Invoke-CargoTest 'plan contract gates (C1-C6)' @('-p', 'plan', '--test', 'contracts', '--', '--test-threads=1', '--nocapture')
Invoke-CargoTest 'plan core suites' @(
    '-p', 'plan',
    '--test', 'far_field',
    '--test', 'face_touch',
    '--test', 'generalize',
    '--test', 'hard_track',
    '--test', 'kit_field_edges',
    '--', '--nocapture'
)
Invoke-CargoTest 'plan kit_unfold zero-tax isolated' @('-p', 'plan', '--test', 'kit_unfold', '--', '--test-threads=1', '--nocapture')

if (-not $Quick) {
    Invoke-CargoTest 'plan real_time superflat latency' @('-p', 'plan', '--test', 'real_time', '--', '--nocapture')
}

Invoke-CargoTest 'pathtracing_native resident + schema' @('-p', 'pathtracing_native')

if ($IncludeGpu) {
    Invoke-CargoTest 'plan gpu learner & batching' @('-p', 'plan', '--features', 'gpu', '--lib')
    Invoke-CargoTest 'gpu kernels (OpenCL vs CPU)' @('-p', 'gpu', '--', '--test-threads=1', '--nocapture')
    Write-Host "`n=== GATE: gpu-bench ===" -ForegroundColor Cyan
    & cargo run --manifest-path $manifest --release -p gpu --bin gpu-bench
    if ($LASTEXITCODE -ne 0) {
        throw "GATE FAILED: gpu-bench (exit $LASTEXITCODE)"
    }
}

if ($IncludeBot) {
    foreach ($ver in @('26.3', '26.2')) {
        Write-Host "`n=== GATE: bot build ($ver) ===" -ForegroundColor Cyan
        & powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $Root 'bot\build.ps1') -McVersion $ver
        if ($LASTEXITCODE -ne 0) {
            throw "GATE FAILED: bot build $ver (exit $LASTEXITCODE)"
        }
    }
}

Write-Host "`nNOTE: minton_gate and deviation fixture rows referencing uncommitted region chunks ([2,-1], [18,-31] in r.0.-1.mca) are omitted here until region fixtures are synced cleanly." -ForegroundColor Yellow
Write-Host "`n=== ALL GATE CHECKS PASSED ===" -ForegroundColor Green
