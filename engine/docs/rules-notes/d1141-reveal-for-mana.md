# D-1141 Revealing cards during mana resolution

See [mana resolution](605-mana-abilities-costs-and-yields.md),
[revealing a card](d538-reveal-additional.md), [CR 106.5, 106.7, 106.12a, 601.2a, 605.1a, 605.2, 605.3b, 608.2d, 701.20](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

* Tapping is the cost. Revealing cards in hand is a choice during
  immediate resolution of the mana ability. With priority the
  player can reveal none, including when no cards match. A player
  who reveals no cards gets no mana and triggers no tap-for-mana
  trigger dependent on production.
* A spell announced from hand is already on the stack. Exclude
  that card from projections even before moving it. Revealed cards
  remain in hand and are eligible again on another activation.
* The player making the selection can see legal options. Only
  selected cards are revealed to other players. Preserve the
  pending selection through save and restore.
* During a payment the remaining possible resources constrain
  the minimum number to reveal. Include production multipliers
  and tap triggers only when a nonzero number was chosen. The
  selected cards do not change zones.

Require Forge's complete `Reveal` → `Mana` → `Cleanup` chain with
a fixed colorless rate and a hand card-type filter. Invented games
in `forge_reveal_mana.rs`.
