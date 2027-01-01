# D-139 — Phyrexian mana

Checked the [rules effective 2026-11-06](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
See the extracts for [107.4f and 700.5](d110-mana-riders.md),
[118.3, 118.12, 601.2 and 602.2](601-casting-602-activating-605-mana.md),
[119.4 and 119.8](d111-modes-and-life.md), [118.9](118.9-alternative-costs.md)
and [903.4](903-commander.md).

> 202.3g Each Phyrexian mana symbol in a card’s mana cost contributes 1 to its mana value.

- CR 107.4f, 202.3g, 700.5, 903.4. A single-color Phyrexian symbol is
  colored, even when paid with life. It contributes once to devotion.
- CR 601.2b–c, 602.2b. Announce how many symbols of each color are being
  paid in mana and how many with two life each before taking targets.
  Equal symbols have equivalent assignments. These choices are part of a
  single cost, so they also work alongside an alternative cost or hybrid
  symbols. Casting for free waives the mana cost.
- CR 118.3, 119.4, 119.8, 601.2f–h. Life and mana are paid only after
  targets. Each offer must leave enough mana and life for the *entire*
  payment, including other life costs and mana abilities. A player can
  spend their last two life if able to lose life. A generic discount
  cannot substitute for colored mana or life.
- CR 118.12. A payment during resolution uses the same choices for its
  actual cost. It does not announce a new stack object.

Forge's pinned `ManaCostShard.java` encodes these symbols as `WP`, `UP`,
`BP`, `RP` and `GP`. The three-way hybrid Phyrexian symbols are distinct
and stay blocked. Mana-producing abilities with Phyrexian activation costs
also stay blocked because they run inside the mana planner.
