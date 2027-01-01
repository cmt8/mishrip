# D-2467. Count marked cards after a combat-damage exile

See the [Comprehensive Rules, 2026-11-06](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt) and [Etrata, the Silencer rulings, 2018-10-05](https://mtg.wtf/card/pgrn/170s/Etrata-the-Silencer).

- CR 603.3d, 608.2b. The player dealt combat damage determines the target’s required controller. A trigger without a legal creature target cannot be stacked. An illegal sole target at resolution stops all instructions, including the shuffle.
- CR 111.6–7, 400.7j, 608.2c, 713.8c, 731.3c. First exile the creature. Place a counter on each actual card found in exile, including separate components. A token can be targeted but cannot be one of the cards. The normal permanent counter replacements only see battlefield objects.
- CR 104.3e, 108.3, 608.2h, 903.9a. Count distinct cards owned by the damaged player in exile with at least one such counter. Test after marking the arrivals and before the next state-based action. A stolen creature may add to another player’s total. Count all qualifying cards regardless of who put the counters there.
- CR 400.7, 701.24c, 903.9b. The source’s owner shuffles their library even if the source is gone or a commander takes the command-zone replacement. Only the same battlefield object can move. The trigger carries its source’s owner separately from its controller and the damaged player. This fact is absent from all earlier actions and saves.
- Forge’s source-presence guard models whether the object can move. Require the printed owner-shuffle and ownership clauses before translating the complete linked chain. Apply CR 701.24c even when the move itself has become impossible.
