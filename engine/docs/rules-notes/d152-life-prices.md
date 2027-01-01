# D-152 — Life determined as an ability is activated

[Comprehensive Rules effective 2026-11-06](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
See [the activation and cost extracts](601-casting-602-activating-605-mana.md)
and the War Room rulings in the
[Commander Legends release notes](https://magic.wizards.com/en/news/feature/commander-legends-release-notes-2020-11-06).

- CR 602.2b and 601.2f–h. Determine the total cost and lock it in
  before activating mana abilities. Do not recalculate the charge when
  mana abilities change life totals, counters or the source itself.
- CR 107.1b, 118.3 and 119.4. A payment cannot be negative or exceed
  available life. Paying zero is possible. Round half a life total up
  only when the instruction calls for that rounding.
- CR 122.1. For a price per counter, count the named kind on the source.
- CR 903.3, 903.4a. The appropriate commander is the activating player's.
  Count the union of the identities established before the game, even
  when a commander has changed zones, controller or characteristics.
  Distinguish a commander with no colors (the price is zero) from a
  missing commander (the price is undefined so the ability is unavailable).

The supported Forge forms use an explicit `PayLife<X>` in the cost of a
nonmana battlefield ability. A bare X, unrelated game-type restrictions,
and a player-chosen payment are separate cases.
