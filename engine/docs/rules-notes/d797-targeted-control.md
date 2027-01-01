# D-797 — Give an opponent control of the source

Read [casting and activation](601-casting-602-activating-605-mana.md),
[resolution](608-resolution.md) and [control](d374-opponent-resolves.md).

- CR 602.2b, 601.2c, 702.11c and 608.2b (2026-11-06).
  Target the opponent before paying the activation cost. Check
  legality again when resolution begins. Losing the only target
  stops the entire ability, including earlier instructions.
- CR 113.7a, 400.7, 608.2c, 611.2a–c and 613.1b. Complete
  the draws for the ability's controller even if the source left
  in response. Change control only of its original permanent,
  with no duration. Leave ownership and tapped status untouched.
- Forge [GainControl](../forge/effects.md) uses Defined for the
  object when the target is a player. With no NewController the
  targeted player gains control.
