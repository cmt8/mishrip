# "Each player draws X cards"; "the greatest number of cards a player discarded this way" (D-113 part 4)

Comprehensive Rules effective 2026-11-06 (`docs/rules/MagicCompRules.txt`), quoted. Tests:
`crates/harness/tests/forge_each_player_draws.rs`.

> **701.9a** To discard a card, move it from its owner’s hand to that player’s graveyard.

> **608.2h** If an effect requires information from the game (such as the number of creatures
> on the battlefield), the answer is determined only once, when the effect is applied. …

> **121.2.** Cards may only be drawn one at a time. If a player is instructed to draw multiple
> cards, that player performs that many individual card draws.

> **101.4.** If multiple players would make choices and/or take actions at the same time, the
> active player … makes any choices required, then the next player in turn order … Then the
> actions happen simultaneously. …

Reading:
- "Each player discards their hand, then draws cards equal to the greatest number of cards a
  player discarded this way": the number is determined once (608.2h), from what was really
  discarded — the cards each player put into the graveyard this way — and is the same for
  every player; each then draws that many (121.2), in APNAP order.
- "Each player draws X cards" with X fixed by the spell (X paid, counters on the source): X is
  determined once, as the instruction is applied.
