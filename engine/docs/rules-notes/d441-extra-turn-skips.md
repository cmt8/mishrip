# D-441 — Skipping extra turns and attacking a player in numbers

Comprehensive Rules effective November 6, 2026.
[CR 500.7, 800.4j–m](d189-extra-turns.md),
[CR 614.1b, 614.10–10a and 616.1](614-616-replacement-prevention.md),
[CR 508.1b,m, 508.3 and 508.4](d308-attack-declaration-checks.md),
[CR 603.2c](603-triggered-abilities.md),
[Forge replacement and trigger fields](../forge/triggers-statics-replacements-keywords.md).

- Insert extra turns as normal. Immediately before each would
  begin, use current replacement effects. Resolve competition
  by the affected player's choice. A skipped turn consumes
  exactly one scheduled turn. It has no turn number, beginning,
  steps or delayed loss. Effects waiting for a player's next turn
  continue to wait. Return to the existing schedule in order.
- A player attacking you with N or more creatures is a single
  declaration event. Count only creatures actually declared
  against you as a player. Exclude attackers directed at your
  planeswalker, attackers directed elsewhere and creatures
  put into combat. Evaluate this once at declaration.
- An ability sharing several trigger events still triggers on
  each occurrence. The cast and draw counts in such an ability
  are per player each turn, including off-turn actions.

Invented games in `tests/forge_extra_turn_skips.rs`.
