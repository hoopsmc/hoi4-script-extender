# Remember a choice in the next campaign

The harbour master asks what to do with a fleet at the gates. The player can
admit it or turn it away. In a new campaign the ledger recalls that choice, even
if the player closed the game. The entry can also be erased.

Multiplayer is planned, untested and switched off. This Windows example requires the optional build
`cargo build --release --locked --features campaign-memory`. The standard DLL
does not store story choices. This feature still needs an in-game check.

## Try it

Copy `hse_harbour.mod` and the `hse_harbour` folder into your local mod directory.
Enable the mod, start a campaign and open **The harbour master's ledger** under
Decisions. Let one game hour pass after each choice.

1. Choose **Read the ledger**. With no previous entry the ledger is empty.
2. Choose **Turn the fleet away and record the choice**. Wait for the confirmation.
3. Close the game. Start a new campaign with the same mod and read the ledger.
   It should now say that you turned the fleet away.
4. Choose **Erase the entry for future campaigns**. The first reading in your
   current save stays the same. A fresh campaign will find the ledger empty.

## Use it in another story

Copy the `hse_feature_campaign_memory` trigger stub. Add a plain UTF-8 file
named `hse/memory.txt` to your unpacked mod. This example declares two possible
values for a slot called `demo_harbour`.

```text
memory 1
slot demo_harbour 2
```

Ask for the previous choice once, in country scope. Give the player a useful
first meeting if the trigger is false or the entry is unavailable.

```text
if = {
    limit = { hse_feature_campaign_memory = yes }
    set_country_flag = hse_recall_demo_harbour
}
```

A request runs after an hour. Its on_action has the requesting country as ROOT.
Turn the answer into a normal saved flag. The example uses these actions in
`hse_harbour/common/on_actions/hse_harbour.txt`.

| Reply | Meaning |
|---|---|
| `hse_on_recall_demo_harbour_empty` | No previous entry |
| `hse_on_recall_demo_harbour_1` | The player admitted the fleet |
| `hse_on_recall_demo_harbour_2` | The player turned it away |
| `hse_on_remember_demo_harbour` | The new entry is on disk |
| `hse_on_forget_demo_harbour` | No entry remains |
| `hse_on_memory_demo_harbour_unavailable` | Conflicting orders, invalid value or file error |

Write a new entry only when the player makes a choice. For example, put this
in the second option of a country event.

```text
set_country_flag = { flag = hse_remember_demo_harbour value = 2 }
```

To erase it, use `set_country_flag = hse_forget_demo_harbour`. Wait for a reply
before the next request. Multiple requests for one slot in the same hour fail
together. Two writes to the very same country flag follow the game's usual rule
for replacing its value before the extender sees it.

## What survives

The profile keeps one number per slot. The file is local to this Windows user
and to the mod's folder. Moving the mod or changing the slot name starts a
separate history. All enabled mods share script flags and on_actions. Keep
these choices suitable for sharing with the rest of the playset.

The directory is `%LOCALAPPDATA%\hoi4-script-extender\memories`. The first
write finishes in a separate file before the game makes it visible. A power
cut can leave a `.new-*` draft there. The game ignores it and the slot can
still be written. Each 160-byte `.bin` has room for the previous value in
case a later write stops early. The game creates an entry only on a write. Erase it
with the decision before removing the mod. With the game closed, deleting the
contents of this directory resets **all** local stories using this feature.

Reloading an old save leaves the local entry in place. If that save still has
a pending write, it will run on the next hour. In the example the first answer
is saved in the campaign so later changes to the ledger cannot rewrite it.

Use a unique prefix. Slot names start with a lowercase letter, then use lowercase
letters, digits or underscores, up to 40 characters. The last number on a line
sets the highest permitted value, between 1 and 32767. Allow up to 16 slots
across the whole playset and 4 KiB per declaration file. A bad declaration or
duplicate slot disables the feature.
