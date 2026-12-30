# Misst die veröffentlichte .NET-App auf demselben Rechner mit denselben Wallpapern (Prozessorzeit und privater Speicher aller Prozesse).
param([string]$Out)
$ErrorActionPreference = 'Stop'; New-Item -ItemType Directory -Force (Split-Path $Out) | Out-Null
Invoke-WebRequest https://github.com/samet04/AsciiLive/releases/download/v1.9.0/AsciiLive-win-x64.zip -OutFile net.zip; Expand-Archive net.zip net -Force
$exe = (Get-ChildItem net -Recurse -Filter AsciiLive.exe | Select-Object -First 1).FullName; $data = "$env:APPDATA\AsciiLive"; New-Item -ItemType Directory -Force $data | Out-Null
function Tree($id) { $id; Get-CimInstance Win32_Process -Filter "ParentProcessId=$id" | Where-Object { $_.ProcessId -ne $id } | ForEach-Object { Tree $_.ProcessId } }
foreach ($w in 'kirschbluete', 'matrix', 'neonwolf', 'lavalampe', 'schwarzes-loch') {
  '{"defaultWallpaper":"builtin/' + $w + '","checkUpdates":false,"pauseWhenCovered":false,"pauseOnFullscreen":false,"pauseOnBattery":false}' | Set-Content "$data\settings.json"
  $p = Start-Process $exe -ArgumentList '--tray' -PassThru; Start-Sleep 14; $ids = Tree $p.Id | Sort-Object -Unique | Where-Object { (Get-Process -Id $_ -ErrorAction SilentlyContinue).Name -in 'AsciiLive', 'msedgewebview2' }
  $t = { (Get-Process -Id $ids -ErrorAction SilentlyContinue | Measure-Object -Property CPU -Sum).Sum }; $a = & $t; Start-Sleep 10; $b = & $t
  $m = (Get-Process -Id $ids -ErrorAction SilentlyContinue | Measure-Object -Property PrivateMemorySize64 -Sum).Sum / 1MB
  "DOTNET {0}: {1:0.0} % eines Kerns, {2:0} MB privat, {3} Prozesse" -f $w, (($b - $a) * 10), $m, $ids.Count | Tee-Object -Append $Out
  Get-Process -Id $ids -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep 3
}
