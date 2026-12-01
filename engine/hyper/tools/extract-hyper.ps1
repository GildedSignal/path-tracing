param(
    [string]$Dependencies = $env:PATHTRACING_DEPS,
    [string]$Build = 'D:/path-tracing-target/hyper-extract',
    [string]$McVersion = $env:PATHTRACING_MC_VERSION,
    [string]$Output
)
$ErrorActionPreference = 'Stop'
if (-not $McVersion) { $McVersion = '26.3' }
if (-not $Dependencies) { $Dependencies = 'D:/path-tracing-deps/data' }
$RepoRoot = Split-Path -Parent (Split-Path -Parent (Split-Path -Parent $PSScriptRoot))
. "$RepoRoot/scripts/common.ps1" -McVersion $McVersion -Dependencies $Dependencies
if (-not (Test-Path (Join-Path $Jdk 'javac.exe'))) {
    $fallbackJdk = Join-Path $env:LOCALAPPDATA 'ImmersiveMinecraft/data/java/java-runtime-epsilon/bin'
    if (Test-Path (Join-Path $fallbackJdk 'javac.exe')) { $Jdk = $fallbackJdk }
}
$jar = Get-VerifiedClientJar
$Build = Join-Path ([IO.Path]::GetFullPath($Build)) $McVersion
if (-not $Output) { $Output = Join-Path $Root "engine/hyper/data/$McVersion" }
$Output = [IO.Path]::GetFullPath($Output)
$null = New-Item -ItemType Directory -Force $Build, $Output

$libs = @(Get-ServerBundleClasspath "$Build/vanilla" | Where-Object { $_ -like '*/libraries/*' -or $_ -like '*\libraries\*' })
$classpath = (@($Build, $jar) + $libs) -join ';'

$extractor = Join-Path $Root "engine/hyper/tools/ExtractHyper.java"
& "$Jdk/javac.exe" -cp $classpath -d $Build $extractor
if ($LASTEXITCODE -ne 0) { throw "ExtractHyper compilation failed for $McVersion" }

Push-Location $Build
try {
    & "$Jdk/java.exe" -cp $classpath ExtractHyper $jar $Output $McVersion
    if ($LASTEXITCODE -ne 0) { throw "ExtractHyper execution failed for $McVersion" }
} finally {
    Pop-Location
}
Get-FileHash $jar -Algorithm SHA256
