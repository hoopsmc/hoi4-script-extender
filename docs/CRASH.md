# Find where HOI4 crashed

The reader shows where the fault happened, whether the extender was in the call chain, the last log lines, the calls and one thing to try. A mod can trigger a fault inside the game. A frame or a nearby warning alone cannot prove the cause.

Run this from the project folder with Python 3. No extra packages are needed.

~~~text
py -3 scripts/crash.py
py -3 scripts/crash.py "path to one crash folder"
~~~

The first command picks the newest dump under `Documents/Paradox Interactive/Hearts of Iron IV/crashes`. The reader checks the crash folder, Steam's default game folder and Windows for matching files. Add `--images "game folder"` for another install. If a file is missing or differs, the chain stops there. Addresses count from the start of each module.

Keep `hse.log` from `%LOCALAPPDATA%\hoi4-script-extender` with the dump before restarting. The extender replaces it on launch and gives no time per line. A matching `winmm.dll` identifies the extender. A matching linker map beside it can also name its functions.

**Before posting**, remember that a dump can contain private memory, account details, messages and file paths. Share only the text you have checked and redacted.
