# Extort (D-188)

- [CR 702.101 (November 6, 2026)](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
  Each instance triggers separately for a spell its controller casts.
  On resolution that player can spend a white or black mana. If paid,
  each opponent loses one life and the controller gains the total lost.
- [CR 603.5](603-triggered-abilities.md) and [hybrid payment](d124-hybrid-mana.md).
  Use a separate payment window for each resolving trigger. Mana
  restricted to casting spells or activating abilities cannot pay here.
  A copy placed on the stack [isn't cast](707-copies.md).
- [CR 903.4c](903-commander.md). The hybrid symbol in the reminder
  for extort contributes no colors to a card's identity.
- [Life restrictions](d111-modes-and-life.md). Count the decrease in
  each opponent's total and apply a single gain for the sum.

Invented games in `crates/harness/tests/forge_extort.rs`.
