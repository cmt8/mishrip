# D-2426 — Self-exile before a shared shuffle

[CR 101.4, 121.2c, 608.2c–f, 608.2m–n, 701.24a,c, 701.26b, 704.5e, 707.10](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [Time Spiral's current wording](https://mtg.wtf/card/usg/103/Time-Spiral).

- When self-exile is the first instruction, the resolving spell leaves
  the stack before the shuffle. The remaining instructions still resolve
  fully. The spell cannot reach the graveyard a second time on completion.
- The same applies to a spell copy. Exiling the copy leaves the original
  spell alone. A copy outside the stack ceases to exist at the next check
  for state-based actions.
- Simultaneously move the players' hands and graveyards. Shuffle every
  affected library, even with no incoming cards. Each player draws in
  APNAP order, finishing their draws before the next player begins.
- Any subsequent optional untaps are chosen during resolution by the
  spell's controller. Lands can belong to any player.
- The script may put the self-exile link after the draws. Accept that
  inversion only when the complete chain and the printed instruction
  order agree on every other detail. Preserve the earlier guard against
  arbitrary instructions before a shuffle.
