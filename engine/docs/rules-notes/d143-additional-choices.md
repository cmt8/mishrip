# D-143 — Choosing one mandatory additional cost

Rules effective 2026-11-06. See the extracts for
[118.8–9](118.9-alternative-costs.md),
[118.3 and 601.2a–i](601-casting-602-activating-605-mana.md)
and [the payment pipeline](d130-exile-costs.md).

- CR 118.8a–b, 601.2b. A spell can require one of several additional
  payments. Choose exactly one as the spell is announced, before targets.
  Announcing an alternative cost is a separate choice.
- CR 118.8d, 118.9d and 601.2f. Keep the printed mana cost and mana value
  unchanged. Add the chosen payment to the base cost being paid, even if
  the spell is cast without paying its mana cost. Apply cost increases
  and then decreases to the result.
- CR 118.3 and 601.2a, g–h. Only offer choices payable in full. The
  spell will already have left its old zone. Pick specific cards for a
  discard, sacrifice, tap or exile payment after making mana. A player
  may tap a permanent for mana and sacrifice it, but cannot sacrifice
  it twice.

The pinned Forge `GameActionUtil.getAdditionalCostSpell` splits
`AlternateAdditionalCost` on colons and appends the selected cost to the
spell's normal payments. See the
[keyword reference](../forge/triggers-statics-replacements-keywords.md).
A script with even one unimplemented option must remain blocked.
