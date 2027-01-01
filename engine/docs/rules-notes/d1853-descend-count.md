# D-1853 Count each permanent card that entered your graveyard

* [CR 700.11, 712.8a](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt) and [D-829](d829-descended.md). Count every actual permanent card arrival in its owner's graveyard. Exile replacements, tokens, spell copies and instants going to the graveyard do not count. The first land arrival is tracked separately and never ends the descent count.
* [CR 608.2h](608-resolution.md). The amount reads the controller’s current history at resolution. A descent earlier than the watcher or after its trigger contributes even if the card later leaves the graveyard. At zero an unconditional end-step ability still triggers.
* Preserve the prior boolean as the first occurrence and omit zero additional occurrences from saves and public views. Both fields reset with the turn. Loading a save from before this feature can recover only the first descent in its current turn.
