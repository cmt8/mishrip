# D-1112 — Exile cards to an independent mana value total for each opponent

[Comprehensive Rules, November 6, 2026](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
202.3, 401.1, 406.3, 608.2f, 609.3, 709.4b, 712.8a.
See [D-1066](d1066-total-exile.md) for mana value in exile.

* Each opponent tracks a separate total. Exile one top card from
  every unfinished library simultaneously, evaluate the cards in
  exile, and repeat only for opponents still below the threshold.
  Use actual exiles. Existing cards in exile do not contribute.
* A land normally contributes zero. Treat X as zero in exile. Use
  both halves of a split card. Stop at or above the total. A player
  unable to exile further cards is finished even short of the total.
  This is neither a draw nor a mill. Exiling an entire library
  does not itself cause that player to lose.

Invented cases in `tests/forge_opponent_exile_totals.rs`.
