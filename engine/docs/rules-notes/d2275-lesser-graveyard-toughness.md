# D-2275 — A graveyard target with toughness below that of a creature that died

Checked the [Commander Legends release notes](https://magic.wizards.com/en/news/feature/commander-legends-release-notes-2020-11-06)
for Colfenor, the Last Yew and the [2026-11-06 rules](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

* CR 603.2c, 603.6c and 603.10a. A simultaneous departure of the
  source and other controlled creatures can cause multiple triggers.
  Each uses one creature's toughness immediately before it died, including
  counters and continuous effects. Retain its signed value under CR 107.1b.
* CR 400.7, 713.8c and 731.3c. The card formed by this particular
  death is excluded. Track all cards formed by the same merged or
  melded permanent. A different simultaneous death does not impose
  an exclusion on this ability. A later zone change creates a new object.
* CR 603.3d, 601.2c and 608.2b. Choose zero or one legal target when
  putting the trigger on the stack. Check its identity, the controller's
  graveyard, creature type and current toughness again on resolution.
  Equal toughness fails. The comparison still uses the departed
  creature's frozen toughness even if the originating card moved.
