<#
.SYNOPSIS
Detached vanilla Minecraft 26.3 live-server loot audit for engine/hyper.
Boots an isolated scratch 26.3 server on ports 25626/25636 (never touching
D:\path-tracing-rigs or Julien's world), draws live /loot samples via RCON,
and validates empirical drop support and frequencies against engine/hyper/data/26.3/loot.tsv.
#>
[CmdletBinding()]
param(
  [int]$TimeoutSeconds = 90
)

$ErrorActionPreference = 'Stop'
$RepoRoot   = Split-Path -Parent (Split-Path -Parent (Split-Path -Parent $PSScriptRoot))
$JavaExe    = Join-Path $env:LOCALAPPDATA 'ImmersiveMinecraft\data\java\java-runtime-epsilon\bin\java.exe'
$ServerJar  = 'D:\path-tracing-deps\minecraft-26.3-server.jar'
$Evidence   = 'D:\path-tracing-evidence\hyper-audit-26.3'
$ScratchDir = Join-Path $Evidence 'scratch-server'
$LootTsv    = Join-Path $RepoRoot 'engine\hyper\data\26.3\loot.tsv'
$ReportPath = Join-Path $Evidence 'audit-report.txt'

$ServerPort = 25626
$RconPort   = 25636
$RconPass   = 'hyperaudit'

if (-not (Test-Path -LiteralPath $JavaExe)) { throw "Java not found at $JavaExe" }
if (-not (Test-Path -LiteralPath $ServerJar)) { throw "Server jar not found at $ServerJar" }
if (-not (Test-Path -LiteralPath $LootTsv)) { throw "Extracted loot.tsv not found at $LootTsv" }

New-Item -ItemType Directory -Force $Evidence | Out-Null
New-Item -ItemType Directory -Force $ScratchDir | Out-Null

# Load extracted piglin_bartering support from loot.tsv
$barterLine = Get-Content -LiteralPath $LootTsv | Where-Object { $_ -match "`tminecraft:gameplay/piglin_bartering`t" } | Select-Object -First 1
if (-not $barterLine) { throw "gameplay/piglin_bartering not found in $LootTsv" }
$cols = $barterLine.Split("`t")
$poolParts = $cols[4].Split('@', 3)
$expectedBarterTotalWeight = [int]$poolParts[1]
$expectedBarterItems = [System.Collections.Generic.HashSet[string]]::new()
foreach ($en in $poolParts[2].Split(';')) {
  $ep = $en.Split('@')
  if ($ep.Length -ge 2 -and $ep[1].StartsWith('item:')) {
    $rawId = ($ep[1].Substring(5) -replace '\[.*$', '')
    $null = $expectedBarterItems.Add($rawId)
    # enchant_randomly transforms minecraft:book into minecraft:enchanted_book at drop time
    if ($rawId -eq 'minecraft:book') {
      $null = $expectedBarterItems.Add('minecraft:enchanted_book')
    }
  }
}

# Prepare isolated scratch server files
"eula=true`n" | Set-Content -LiteralPath (Join-Path $ScratchDir 'eula.txt') -Encoding ASCII
$props = @(
  "server-port=$ServerPort",
  "rcon.port=$RconPort",
  "enable-rcon=true",
  "rcon.password=$RconPass",
  "online-mode=false",
  "level-type=minecraft\:flat",
  "spawn-protection=0",
  "max-tick-time=-1",
  "view-distance=4",
  "simulation-distance=4",
  "allow-nether=false",
  "generate-structures=false",
  "difficulty=peaceful",
  "gamemode=creative"
) -join "`n"
$props | Set-Content -LiteralPath (Join-Path $ScratchDir 'server.properties') -Encoding ASCII

$stdoutLog = Join-Path $Evidence 'server-stdout.log'
$stderrLog = Join-Path $Evidence 'server-stderr.log'
$proc = $null

function Test-TcpPort([string]$HostName, [int]$Port) {
  $c = New-Object Net.Sockets.TcpClient
  try { $c.ConnectAsync($HostName, $Port).Wait(300) -and $c.Connected } catch { $false } finally { $c.Dispose() }
}

function Parse-SnbtItems([string]$Response) {
  # Parse top-level {...} compounds inside `... [{...}, {...}]` safely even when `components: {...}` has nested braces.
  $results = New-Object 'System.Collections.Generic.List[pscustomobject]'
  $lb = $Response.IndexOf('[')
  $rb = $Response.LastIndexOf(']')
  if ($lb -lt 0 -or $rb -le $lb) { return $results }
  $inner = $Response.Substring($lb + 1, $rb - $lb - 1)
  $depth = 0
  $inStr = $false
  $esc = $false
  $start = -1
  $topItems = New-Object 'System.Collections.Generic.List[string]'
  for ($i = 0; $i -lt $inner.Length; $i++) {
    $ch = $inner[$i]
    if ($inStr) {
      if ($esc) { $esc = $false }
      elseif ($ch -eq '\') { $esc = $true }
      elseif ($ch -eq '"') { $inStr = $false }
      continue
    }
    if ($ch -eq '"') { $inStr = $true; continue }
    if ($ch -eq '{') {
      if ($depth -eq 0) { $start = $i }
      $depth++
    } elseif ($ch -eq '}') {
      $depth--
      if ($depth -eq 0 -and $start -ge 0) {
        $topItems.Add($inner.Substring($start, $i - $start + 1))
        $start = -1
      }
    }
  }
  foreach ($comp in $topItems) {
    # Strip nested braced substrings so top-level id/count match unambiguously
    $flat = [Text.StringBuilder]::new()
    $d = 0; $s = $false; $e = $false
    for ($i = 0; $i -lt $comp.Length; $i++) {
      $ch = $comp[$i]
      if ($s) {
        if ($e) { $e = $false }
        elseif ($ch -eq '\') { $e = $true }
        elseif ($ch -eq '"') { $s = $false }
        if ($d -le 1) { $null = $flat.Append($ch) }
        continue
      }
      if ($ch -eq '"') { $s = $true; if ($d -le 1) { $null = $flat.Append($ch) }; continue }
      if ($ch -eq '{') { $d++; continue }
      if ($ch -eq '}') { $d--; continue }
      if ($d -le 1) { $null = $flat.Append($ch) }
    }
    $topText = $flat.ToString()
    $idMatch = [regex]::Match($topText, 'id:\s*"([^"]+)"')
    $cntMatch = [regex]::Match($topText, '(?i)count:\s*(\d+)b?')
    if ($idMatch.Success) {
      $cnt = if ($cntMatch.Success) { [int]$cntMatch.Groups[1].Value } else { 1 }
      $results.Add([pscustomobject]@{ Id = $idMatch.Groups[1].Value; Count = $cnt })
    }
  }
  return $results
}

$rconClient = $null
try {
  Write-Host "Starting scratch 26.3 server on port $ServerPort / RCON $RconPort..."
  $proc = Start-Process -FilePath $JavaExe `
    -ArgumentList @('-Xms1G', '-Xmx2G', '-jar', $ServerJar, 'nogui') `
    -WorkingDirectory $ScratchDir `
    -RedirectStandardOutput $stdoutLog `
    -RedirectStandardError $stderrLog `
    -WindowStyle Hidden `
    -PassThru

  $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
  while (-not (Test-TcpPort '127.0.0.1' $RconPort)) {
    if ($proc.HasExited) {
      $errTxt = if (Test-Path $stderrLog) { Get-Content -Raw $stderrLog } else { '' }
      $outTxt = if (Test-Path $stdoutLog) { Get-Content -Raw $stdoutLog } else { '' }
      throw "Scratch 26.3 server exited prematurely (code $($proc.ExitCode)):`n$outTxt`n$errTxt"
    }
    if ((Get-Date) -gt $deadline) {
      throw "Timed out waiting for RCON port $RconPort after $TimeoutSeconds s"
    }
    Start-Sleep -Milliseconds 500
  }

  # Connect RCON
  $rconClient = [Net.Sockets.TcpClient]::new('127.0.0.1', $RconPort)
  $rconClient.ReceiveTimeout = 10000
  $rconClient.SendTimeout = 10000
  $stream = $rconClient.GetStream()
  $reader = [IO.BinaryReader]::new($stream)
  $nextId = 1

  $sendRcon = {
    param([int]$type, [string]$body)
    $id = $script:nextId++
    $bytes = [Text.Encoding]::UTF8.GetBytes($body)
    $ms = [IO.MemoryStream]::new()
    $w = [IO.BinaryWriter]::new($ms)
    $w.Write([int](10 + $bytes.Length)); $w.Write($id); $w.Write($type); $w.Write($bytes); $w.Write([byte]0); $w.Write([byte]0)
    $stream.Write($ms.ToArray(), 0, $ms.Length)
    $len = $reader.ReadInt32()
    $rid = $reader.ReadInt32(); $null = $reader.ReadInt32()
    $rbody = [Text.Encoding]::UTF8.GetString($reader.ReadBytes($len - 10)); $null = $reader.ReadBytes(2)
    [pscustomobject]@{ Id = $rid; Body = $rbody }
  }

  $auth = & $sendRcon 3 $RconPass
  if ($auth.Id -eq -1) { throw "RCON auth rejected" }

  # Force-load chunk and helper to sample loot via a barrel at 0 -60 0
  $null = & $sendRcon 2 "forceload add 0 0"
  $null = & $sendRcon 2 "gamerule sendCommandFeedback false"

  function Sample-Loot([string]$Cmd, [int]$TotalRolls, [int]$BatchSize) {
    $counts = @{}
    $done = 0
    while ($done -lt $TotalRolls) {
      $thisBatch = [Math]::Min($BatchSize, $TotalRolls - $done)
      $null = & $sendRcon 2 "setblock 0 -60 0 minecraft:air"
      $null = & $sendRcon 2 "setblock 0 -60 0 minecraft:barrel"
      for ($k = 0; $k -lt $thisBatch; $k++) {
        $null = & $sendRcon 2 $Cmd
      }
      $resp = (& $sendRcon 2 "data get block 0 -60 0 Items").Body
      $items = Parse-SnbtItems $resp
      foreach ($it in $items) {
        if (-not $counts.ContainsKey($it.Id)) { $counts[$it.Id] = 0 }
        $counts[$it.Id] += $it.Count
      }
      $done += $thisBatch
    }
    $counts
  }

  # 1. Piglin bartering (n=200, batch=8 so max ~8 distinct item stacks fit easily in 27-slot barrel)
  Write-Host "Sampling minecraft:gameplay/piglin_bartering (n=200)..."
  $barterCounts = Sample-Loot "loot insert 0 -60 0 loot minecraft:gameplay/piglin_bartering" 200 8
  $barterOutOfSupport = @()
  foreach ($k in $barterCounts.Keys) {
    if (-not $expectedBarterItems.Contains($k)) { $barterOutOfSupport += $k }
  }
  $pearlObs = if ($barterCounts.ContainsKey('minecraft:ender_pearl')) { $barterCounts['minecraft:ender_pearl'] } else { 0 }
  $expPearlMean = 200.0 * (30.0 / [double]$expectedBarterTotalWeight)
  $pearlSe = [Math]::Sqrt(200.0 * (10.0 / 469.0) * (10.0))
  $pearlZ = ($pearlObs - $expPearlMean) / $pearlSe

  # 2. Enderman (n=200, batch=20)
  Write-Host "Sampling minecraft:entities/enderman (n=200)..."
  $endermanCounts = Sample-Loot "loot insert 0 -60 0 loot minecraft:entities/enderman" 200 20
  $endermanBad = @($endermanCounts.Keys | Where-Object { $_ -ne 'minecraft:ender_pearl' })
  $endermanPearls = if ($endermanCounts.ContainsKey('minecraft:ender_pearl')) { $endermanCounts['minecraft:ender_pearl'] } else { 0 }

  # 3. Iron Golem (n=100, batch=10)
  Write-Host "Sampling minecraft:entities/iron_golem (n=100)..."
  $golemCounts = Sample-Loot "loot insert 0 -60 0 loot minecraft:entities/iron_golem" 100 10
  $golemBad = @($golemCounts.Keys | Where-Object { $_ -ne 'minecraft:iron_ingot' -and $_ -ne 'minecraft:poppy' })
  $golemIron = if ($golemCounts.ContainsKey('minecraft:iron_ingot')) { $golemCounts['minecraft:iron_ingot'] } else { 0 }

  # 4. Iron Ore mined with stone pickaxe (n=50, batch=25)
  Write-Host "Sampling minecraft:blocks/iron_ore (n=50)..."
  $null = & $sendRcon 2 "setblock 0 -59 0 minecraft:iron_ore"
  $oreCounts = Sample-Loot "loot insert 0 -60 0 mine 0 -59 0 minecraft:stone_pickaxe" 50 25
  $oreBad = @($oreCounts.Keys | Where-Object { $_ -ne 'minecraft:raw_iron' })
  $oreRaw = if ($oreCounts.ContainsKey('minecraft:raw_iron')) { $oreCounts['minecraft:raw_iron'] } else { 0 }
  $null = & $sendRcon 2 "setblock 0 -59 0 minecraft:air"

  # 5. Blaze without killed_by_player context (n=20) -> must drop 0 (cond_mask = 1 in loot.tsv)
  Write-Host "Sampling minecraft:entities/blaze without killed_by_player (n=20)..."
  $blazeNoPlayerCounts = Sample-Loot "loot insert 0 -60 0 loot minecraft:entities/blaze" 20 20
  $blazeTotal = 0
  foreach ($v in $blazeNoPlayerCounts.Values) { $blazeTotal += $v }

  # 6. Silk Touch predicate (`COND_SILK_TOUCH = 2` in loot.tsv): iron_ore + diamond_pickaxe[silk_touch] -> 10 iron_ore
  Write-Host "Sampling minecraft:blocks/iron_ore + silk_touch (n=10)..."
  $null = & $sendRcon 2 "setblock 0 -59 0 minecraft:iron_ore"
  $silkCounts = Sample-Loot 'loot insert 0 -60 0 mine 0 -59 0 minecraft:diamond_pickaxe[enchantments={"minecraft:silk_touch":1}]' 10 10
  $silkBad = @($silkCounts.Keys | Where-Object { $_ -ne 'minecraft:iron_ore' })
  $silkOre = if ($silkCounts.ContainsKey('minecraft:iron_ore')) { $silkCounts['minecraft:iron_ore'] } else { 0 }
  $null = & $sendRcon 2 "setblock 0 -59 0 minecraft:air"

  # 7. Shears predicate (`COND_SHEARS` in loot.tsv): oak_leaves + shears -> 10 oak_leaves
  Write-Host "Sampling minecraft:blocks/oak_leaves + shears (n=10)..."
  $null = & $sendRcon 2 "setblock 0 -59 0 minecraft:oak_leaves"
  $shearsCounts = Sample-Loot "loot insert 0 -60 0 mine 0 -59 0 minecraft:shears" 10 10
  $shearsBad = @($shearsCounts.Keys | Where-Object { $_ -ne 'minecraft:oak_leaves' })
  $shearsDrops = if ($shearsCounts.ContainsKey('minecraft:oak_leaves')) { $shearsCounts['minecraft:oak_leaves'] } else { 0 }
  $null = & $sendRcon 2 "setblock 0 -59 0 minecraft:air"

  $null = & $sendRcon 2 "stop"

  # Assertions
  $failures = New-Object 'System.Collections.Generic.List[string]'
  if ($expectedBarterTotalWeight -ne 469) { $failures.Add("expected totalWeight 469, got $expectedBarterTotalWeight") }
  if ($barterOutOfSupport.Count -gt 0) { $failures.Add("piglin_bartering out-of-support items: $($barterOutOfSupport -join ', ')") }
  if ([Math]::Abs($pearlZ) -gt 4.0) { $failures.Add("piglin_bartering pearl yield outlier: obs=$pearlObs exp=$([Math]::Round($expPearlMean,2)) z=$([Math]::Round($pearlZ,2))") }
  if ($endermanBad.Count -gt 0) { $failures.Add("enderman unexpected drops: $($endermanBad -join ', ')") }
  if ($endermanPearls -lt 65 -or $endermanPearls -gt 135) { $failures.Add("enderman pearl yield out of 99.9% CI [65,135]: $endermanPearls") }
  if ($golemBad.Count -gt 0) { $failures.Add("iron_golem unexpected drops: $($golemBad -join ', ')") }
  if ($golemIron -lt 350 -or $golemIron -gt 450) { $failures.Add("iron_golem iron_ingot out of 99.9% CI [350,450]: $golemIron") }
  if ($oreBad.Count -gt 0 -or $oreRaw -ne 50) { $failures.Add("iron_ore stone_pickaxe expected 50 raw_iron, got raw=$oreRaw bad=$($oreBad -join ', ')") }
  if ($blazeTotal -ne 0) { $failures.Add("blaze without player killer expected 0 drops (cond_mask=1), got $blazeTotal") }
  if ($silkBad.Count -gt 0 -or $silkOre -ne 10) { $failures.Add("iron_ore silk_touch expected 10 iron_ore, got ore=$silkOre bad=$($silkBad -join ', ')") }
  if ($shearsBad.Count -gt 0 -or $shearsDrops -ne 10) { $failures.Add("oak_leaves shears expected 10 oak_leaves, got drops=$shearsDrops bad=$($shearsBad -join ', ')") }

  $barterSummary = ($barterCounts.GetEnumerator() | Sort-Object Name | ForEach-Object { "$($_.Key)=$($_.Value)" }) -join ', '
  $reportLines = @(
    "=== LIVE 26.3 SERVER LOOT AUDIT ===",
    "Server jar: $ServerJar (port=$ServerPort, rcon=$RconPort)",
    "Note: /loot mine evaluates block loot-table predicates only (bypassing ServerPlayerGameMode.destroyBlock tool-tier gating, which jar_parity.rs checks against Mojang DataComponents.TOOL).",
    "1. gameplay/piglin_bartering (n=200): total_weight=$expectedBarterTotalWeight, out_of_support=$($barterOutOfSupport.Count)",
    "   ender_pearl=$pearlObs (expected=$([Math]::Round($expPearlMean,2)), z=$([Math]::Round($pearlZ,2)))",
    "   all drops: $barterSummary",
    "2. entities/enderman (n=200): ender_pearl=$endermanPearls (expected=100.0, [65,135]), bad=$($endermanBad.Count)",
    "3. entities/iron_golem (n=100): iron_ingot=$golemIron (expected=400.0, [350,450]), poppy=$($golemCounts['minecraft:poppy']), bad=$($golemBad.Count)",
    "4. blocks/iron_ore + stone_pickaxe (n=50): raw_iron=$oreRaw (expected=50), bad=$($oreBad.Count)",
    "5. entities/blaze without player context (n=20): total_drops=$blazeTotal (expected=0, cond_mask=1)",
    "6. blocks/iron_ore + silk_touch (n=10): iron_ore=$silkOre (expected=10, cond_mask=2), bad=$($silkBad.Count)",
    "7. blocks/oak_leaves + shears (n=10): oak_leaves=$shearsDrops (expected=10, cond=shears), bad=$($shearsBad.Count)"
  )
  if ($failures.Count -gt 0) {
    $reportLines += "RESULT: FAILED ($($failures -join '; '))"
  } else {
    $reportLines += "RESULT: PASS (7/7 live server checks matched 26.3 loot.tsv)"
  }
  $reportLines | Set-Content -LiteralPath $ReportPath -Encoding UTF8
  $reportLines | ForEach-Object { Write-Host $_ }

  if ($failures.Count -gt 0) {
    throw "Live 26.3 audit failed: $($failures -join '; ')"
  }
} finally {
  if ($rconClient) { try { $rconClient.Dispose() } catch {} }
  if ($proc -and -not $proc.HasExited) {
    $proc.WaitForExit(3000) | Out-Null
    if (-not $proc.HasExited) {
      try { $proc.Kill() } catch {}
    }
  }
  if ($proc) { $proc.Dispose() }
}
