# D-442 — Additional life to target a permanent with a spell

Comprehensive Rules effective November 6, 2026.
[CR 601.2b–h, 118.3 and 119.4](601-casting-602-activating-605-mana.md),
[CR 115.3, 115.5, 118.9d, 303.4a](d231-target-reductions.md),
[CR 107.3a and 601.2c](d192-variable-targets.md),
[CR 119.8](d111-modes-and-life.md),
[CR 113.2c and 613.1f](613-layers.md),
[CR 707.10](707-spell-copies.md) and
[Forge RaiseCost and ValidTarget](../forge/triggers-statics-replacements-keywords.md).

- Check each live ability of a permanent that the spell targets.
  Apply it once even if separate target words or modes name it
  more than once. Two instances or two different permanents can
  both increase the cost. Check the caster against the current
  controller of the permanent.
- Announce modes, alternate and additional payments, X and
  Phyrexian mana choices before targets. Only offer choices
  admitting a complete legal payment. Combine life for these
  choices, mana abilities and target costs. A player may pay
  their entire life total if they can lose life.
- Count distinct targets within each target group. Respect the
  existing rules for different target words and for a target
  that qualifies for a mana reduction. The cheapest life cost
  can depend on whether the spell qualifies for the reduction.
- Lock the charge with the total cost after choosing targets
  and before activating mana abilities. Treat Aura spells and
  spells cast without paying mana like other spells. Abilities,
  copied spells put directly onto the stack and later changes of
  targets involve no spell casting payment.

Invented games in `tests/forge_target_life.rs`.
