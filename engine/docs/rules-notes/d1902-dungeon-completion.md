# D-1902. Dungeon completion, quantities and triggered controllers

[CR 309.7, 603.2, 603.3a, 608.2h, 701.49c, 704.5t](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt) and [Adventures in the Forgotten Realms release notes, Sefris of the Hidden Ways](https://magic.wizards.com/en/news/feature/adventures-forgotten-realms-release-notes-2021-07-09).

* Removing the dungeon card completes a visit, whether a state-based action did this or a subsequent venture did. Detect completion once, after incrementing the player's count. Choose targets when the triggered ability goes on the stack. The first ability on Sefris checks the creature card in the graveyard and applies its own once-per-turn limit.
* Read a quantity of completed dungeons when the effect asks. A second-spell trigger can see a dungeon completed while that trigger was on the stack. Checking the count at trigger time would give the wrong number of copies.
* For a permanent's own ordinary combat damage trigger, the controller of the damage source at that moment is already the ability controller. An explicit reference to that controller is redundant only for that same source.
