# D-540 — Top-card play permission using distinct powers

Rules effective November 6, 2026. See
[player permissions](402-305-401.5-rules-about-players.md),
[distinct powers](d135-counting.md) and [layers](613-layers.md).

* CR 401.5, 601.3. Before proposing a spell from the top of a
  library, check the player's permission for that card. Permission
  to look alone does not grant permission to cast.
* CR 107.1b, 613.11. A permission for a player is checked after
  the characteristics of all creatures have been determined.
  Count distinct signed powers currently among that player's
  creatures. Counters and other modifiers affect the decision.
* CR 613.4. A condition changing a creature's power or toughness
  within the layer calculation cannot use the same completed view.

Forge uses MayPlay for a permission and DifferentCardPower for
the number of distinct powers. The threshold is supplied by the
static script.
