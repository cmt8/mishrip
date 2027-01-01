# D-1139 Choosing who receives a mana ability's output

See [CR 106 and 605](605-mana-abilities-costs-and-yields.md),
[land additions](d413-land-mana-events.md) and [tapping for mana](d580-tapped-for-mana.md).

* **CR 115.1c, 605.1a, 605.3, 608.2d.** A choice of a player
  without a target is legal during mana resolution. Tap first.
  The activator chooses a player still in the game, including
  themselves. No player receives priority in the middle.
* **CR 106.3, 106.12, 605.4a.** A tap multiplier or a trigger
  watching which player tapped a permanent for mana sees the
  activator. The chosen player's pool gets the actual output of
  that permanent. Additional mana triggered by a land adding
  mana to a specific player's pool uses that recipient.
* **CR 601.2g–h.** The planner can assume the activator chooses
  themselves. On resolution, another recipient is legal in the
  payment plan only when the rest of the resources can pay,
  including any triggered mana paid to the activator.

Accept a single fixed mana symbol and the complete Forge
`ChoosePlayer` → `Mana` link only. Test manual activation,
interactions with payment, production replacement and save/load
in `forge_mana_recipient.rs`.
