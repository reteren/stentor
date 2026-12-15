$ErrorActionPreference = 'Continue'
$shared = 'C:\shared'
$out = "$shared\result.txt"
function Log($m) { Add-Content -Path $out -Value $m -Encoding utf8 }
function Sessions { & "$shared\sessions.exe" 2>&1 | Out-String }
function Stentors { @(Get-Process stentor -ErrorAction SilentlyContinue) }
$app = "$env:LOCALAPPDATA\Stentor\stentor.exe"
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
Log "== windows: $([Environment]::OSVersion.VersionString)"
Log "audio devices: $((Get-CimInstance Win32_SoundDevice | ForEach-Object Name) -join ', ')"

Start-Process "$shared\Stentor_1.0.6_x64-setup.exe" -ArgumentList '/S' -Wait
Log "== install"
Log "exe: $(Test-Path $app)"
Log "uninstall entry: $((Get-ChildItem HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall | Where-Object { (Get-ItemProperty $_.PSPath).DisplayName -eq 'Stentor' } | Measure-Object).Count)"
Log "start menu: $(Test-Path "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Stentor.lnk")"
Log "files: $((Get-ChildItem "$env:LOCALAPPDATA\Stentor" | ForEach-Object Name) -join ', ')"

# A remembered boost for the player, as if set on the slider earlier.
New-Item -ItemType Directory -Force "C:\play", "$env:APPDATA\com.reteren.stentor" | Out-Null
Copy-Item "$shared\tone_player.exe", "$shared\vcruntime140.dll" "C:\play\"
Set-Content "$env:APPDATA\com.reteren.stentor\settings.json" '{"boosts":{"C:\\play\\tone_player.exe":2.0}}' -Encoding ascii
Start-Process "C:\play\tone_player.exe"
Start-Sleep 2
Log "== player before Stentor"; Log (Sessions)

Start-Process $app
Start-Sleep 10
Log "== first start"
Log "processes: $((Stentors).Count), memory MB: $(((Stentors | Measure-Object WorkingSet64 -Sum).Sum / 1MB).ToString('0.0'))"
Log "window: $((Stentors | Where-Object MainWindowTitle | ForEach-Object MainWindowTitle) -join ', ')"
Log "autostart: $((Get-ItemProperty $run -ErrorAction SilentlyContinue).Stentor)"
Log (Sessions)

Start-Process "$shared\Stentor_1.0.6_x64-setup.exe" -ArgumentList '/S' -Wait
Start-Sleep 2
Log "== reinstall over the running app"
Log "processes: $((Stentors).Count), exe: $(Test-Path $app), autostart: $((Get-ItemProperty $run -ErrorAction SilentlyContinue).Stentor)"
Log (Sessions)

Start-Process $app -ArgumentList '--autostart'
Start-Sleep 8
Log "== start by Windows (--autostart)"
Log "processes: $((Stentors).Count), window: $((Stentors | Where-Object MainWindowTitle | Measure-Object).Count), memory MB: $(((Stentors | Measure-Object WorkingSet64 -Sum).Sum / 1MB).ToString('0.0'))"
Log (Sessions)

$dir = "$env:LOCALAPPDATA\Stentor"
Copy-Item "$dir\uninstall.exe" "C:\play\uninstall.exe"
Start-Process "C:\play\uninstall.exe" -ArgumentList '/S', "_?=$dir" -Wait
Start-Sleep 2
Log "== uninstall"
Log "processes: $((Stentors).Count), exe left: $(Test-Path $app)"
Log "autostart value left: $($null -ne (Get-ItemProperty $run -ErrorAction SilentlyContinue).Stentor)"
Log "uninstall entry left: $((Get-ChildItem HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall | Where-Object { (Get-ItemProperty $_.PSPath).DisplayName -eq 'Stentor' } | Measure-Object).Count)"
Log "settings: $(Get-Content "$env:APPDATA\com.reteren.stentor\settings.json" -Raw -ErrorAction SilentlyContinue)"
Log (Sessions)
Log "== done"
