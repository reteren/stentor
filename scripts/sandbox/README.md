# Проверка установщика в Windows Sandbox

Чистая Windows 11, ничего на основной системе не меняется.

1. Сложить в одну папку: установщик, `test.ps1`, `tone_player.exe` и `sessions.exe` (`cargo build --release -p stentor-audio --example tone_player --example sessions`), `C:\Windows\System32\vcruntime140.dll` (нужен этим двум exe, не Stentor).
2. Имя установщика в `test.ps1` поправить под версию.
3. `wsb start --config "<Configuration>…</Configuration>"`: папка подключена как `C:\shared` с записью, сеть выключена, `LogonCommand` запускает `powershell -ExecutionPolicy Bypass -File C:\shared\test.ps1`.
4. `wsb connect --id <id>`: сценарий идёт только после входа пользователя.
5. Итог в `result.txt` той же папки, затем `wsb stop --id <id>`.
