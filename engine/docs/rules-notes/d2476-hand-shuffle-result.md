# D-2476. Counting shuffled hand cards after replacements

Sources: [Comprehensive Rules, 2026-11-06](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt), [Whirlpool Warrior](https://www.mtg.wtf/card/plst/APC-36/Whirlpool-Warrior), [Whirlpool Rider](https://www.mtg.wtf/card/apc/35/Whirlpool-Rider) and [D-452](d452-shuffle-zones.md). No individual ruling changes this sequence.

- CR 608.2c, 608.2e, 121.2c. Resolve the hand movement and library shuffle for everyone before anyone draws. In multiplayer the active player draws their own number first, then the others in turn order.
- CR 614.6, 903.9b. Count only cards actually shuffled into the named library. A commander that went from the hand to the command zone instead contributes zero. CR 701.24c–e still calls for a shuffle, even if the initial set was empty or the library contains fewer than two cards.
- A fresh entry or death trigger can clear its local remembered set before the first hand shuffle. Limit this to the initial complete hand operation, with ordinary local tracking, cleanup and no outer group. Leave the existing repeated per-player activation and spells on the shared simultaneous movement path.
