# D-1678. Count cards discarded this turn

Checked 2026-12-28 against the [2026-11-06 Comprehensive Rules](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt), CR 603.4, 608.2b,h, 701.9a–c, 702.29c, 702.35a and 800.4i.

- Count each card actually discarded, whether for a cost, an instruction or cleanup. Cycling pays a discard cost and counts once. A replacement changing the destination to exile or a hidden zone preserves a discard. Preserve its public count even when the discarded card's characteristics cannot be used.
- Other moves out of a hand do not count. An instruction to discard more cards than are available counts only the cards actually discarded.
- Keep each player's turn history independent of the source. An effect may query earlier events even after a player leaves. Distinguish the total number of cards from the number of players who discarded any.
- Check an intervening condition at both triggering and resolution. Instructions use the totals at their own point in resolution. A player named as a target must remain legal.
