# Changelog

## 0.1.1

Supports the Hearts of Iron IV 1.20.3.0.bb4c (9926) Steam open beta on Windows x64. For 1.20.3.0.ffbb (02c5), use version 0.1.0.

When a mod closes or opens a state or a border, the game may keep showing the previous line. The rule changes at once. The drawn border line follows when the game next redraws it.

In a shared game every player needs the same version of the extender and the same mods. This is new and not tested yet, and in 0.1.1 the effects pause in shared games. Changes to files as the game reads them may affect the checksum.

## 0.1.0

First public release for Windows x64, Hearts of Iron IV 1.20.3.0.ffbb (02c5).

### Mod features

- Run an effect when a province changes hands, a battle ends or a country selects a focus.
- Open or close a border, change terrain and mark states with frost, burned ground or a red or blue glow.
- Add a button or change a property in a shared window without replacing the whole file.
- Check individual features with scripted triggers. The [ability list](ABILITIES.md) gives the syntax and the evidence for each one.

### Installation

- Install with the Windows setup program or copy `winmm.dll` from the ZIP into the game directory. Updates are manual.
- The extender checks the game build at startup and reports which features are available in `%LOCALAPPDATA%\hoi4-script-extender\hse.log`.
- Close the game before removal. A save can retain the results of a mod's actions. Keep a backup.

### Known limits

- Use unpacked mods for feature checks. Trigger files in archives can still answer no when an on-action is active.
- Shallow water next to tinted land can show stepped edges. The tint itself changes the appearance of the map and leaves terrain values alone.
