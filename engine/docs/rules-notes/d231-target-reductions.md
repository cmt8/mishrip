# D-231. Generic mana reduction for a particular target

Comprehensive Rules effective 2026-11-06. See
[casting](601-casting-602-activating-605-mana.md),
[conditions on the cost](d157-conditional-reductions.md),
[targets](d123-cast-targets.md) and
[alternative costs](118.9-alternative-costs.md).

* **109.2, 115.1, 115.3, 115.5.** A target may be a spell,
  permanent, or a card in another zone. A spell cannot target
  itself. Each separate instance of the word target has its own
  restrictions. One qualifying object suffices for a reduction
  that says “if it targets”.
* **118.3, 601.2a–e.** A legal cast needs a complete path through
  target selection and payment. Consider the spell on the stack
  when checking its choices. Restrict each choice to targets that
  still permit completing the cast, considering later targets too.
* **118.7a, 118.9d, 601.2f–h.** Once the caster finishes choosing
  targets, check which reductions apply to that exact set. A
  reduction to generic mana applies after cost increases, once
  for this condition even if several targets qualify. Lock this
  cost before players use mana abilities and pay costs.
* **608.2b.** A target's later change of status or legality does
  not change the cost already paid.

Tests use invented cards in forge_target_reductions.rs.

Pinned Forge CostAdjustment.checkRequirement examines the targets
of each targeted link in the chain. Any matching target of any
link satisfies ValidTarget. UnlessValidTarget inverts that check
and remains a separate unsupported case.

**303.4a.** An Aura spell has a target specified by its enchant ability.
Apply the same legality and payment checks as for an instant or sorcery.
See [Aura rules](303-auras-613-control.md).
