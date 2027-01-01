# D-253. How many cards a player drew this turn

Comprehensive Rules effective 2026-11-06. See
[first and subsequent draws](d195-draws-and-hand-counts.md),
[drawing cards](d113-each-player-draws.md),
[resolution](608-resolution.md), [mana](d102-what-mana-abilities-make.md),
[conditions on a cost](d157-conditional-reductions.md) and
[replacements](614-616-replacement-prevention.md).

* **121.1–2, 121.5, 504.1, 614.6.** Every actual draw contributes
  one, including the draw step draw and draws on other players'
  turns. Skip instructions replaced with something else, drawing
  from an empty library and putting cards directly into a hand.
  The total is public. The identities of drawn cards remain private.
* **601.2f, 605.3, 608.2c,h, 611.3.** Read that player's total at the
  time of determining a cost, producing mana or applying an instruction.
  Earlier draws during the same resolution already count. Continuous
  effects recheck the current total. At the next turn each player's
  count starts over. Among opponents take the highest individual
  total for HighestCardsDrawn, never the sum.

Forge AbilityUtils uses getNumDrawnThisTurn for YouDrewThisTurn and
the CardsDrawn player property. Tests in forge_cards_drawn.rs.
