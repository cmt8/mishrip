# D-262 — Dredge as a replacement for one draw

[Comprehensive Rules, November 6, 2026](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
121.2, 121.6, 603.10a, 614.6, 616.1, 702.52. See
[triggered abilities](603-triggered-abilities.md),
[moving between zones](d112-zone-change-triggers.md) and
[replacements](614.12-enters-tapped-unless.md).

> 121.6b If an effect replaces a draw within a sequence of card draws, the replacement effect is completed before resuming the sequence.

- CR 702.52a–b. Dredge N is active in the graveyard of the player about to
  draw. It is available only with at least N cards still in their library.
  They can take the draw or replace it by milling N and returning that card
  to their hand. Milling follows the normal zone-change rules, including
  effects that exile the milled cards instead.
- CR 121.2, 121.2c, 121.6b and 614.6. Process each draw independently, in
  active-player-first turn order. Finish the mill and the return before
  asking about a later draw. Recheck both the graveyard and library at
  that point. A card just milled can now replace the next draw. A replaced
  draw does not increment draw history or trigger drawing a card.
- CR 603.10a and 608.2. Moving cards out of a graveyard can trigger abilities.
  They wait until the entire resolving instruction finishes. The milled
  cards and the returned card were public before the move to hand.
- CR 616.1. At most one dredge effect can replace each draw. Alternative
  abilities on the same card are choices, never additional instructions
  after replacing that draw.

Invented games in `crates/harness/tests/forge_dredge.rs`.
