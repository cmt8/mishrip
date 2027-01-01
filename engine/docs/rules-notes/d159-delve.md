# D-159 — Delve

Rules effective 2026-11-06. See the extracts for
[702.66a–b and 118.9](118.9-alternative-costs.md),
[601.2a–i and 605](601-casting-602-activating-605-mana.md)
and [moving cards as payment](d130-exile-costs.md).

- CR 702.66a–b. Each card exiled from your graveyard can pay for one
  generic mana in the spell's total cost. Delve works on the stack.
  It supplies neither colored mana nor a colorless mana symbol, and
  cannot fund an activated ability. A token or spell copy is not a card.
- CR 601.2a, b, f. A spell cast out of a graveyard has already left
  it. Announce X first. Compute the total after the alternative cost,
  additional costs, increases and reductions. Delve leaves the total,
  mana value and announced X intact.
- CR 601.2g–h, 605.3b. A mana ability resolves before the spell's costs
  are paid. A card that it has put into your graveyard can pay for
  generic mana via delve. A card redirected to exile cannot. Only the
  actual payment moves the selected cards. A player may use fewer cards
  and spend mana, or use delve while mana is floating.
- CR 400.7, 601.2i, 603.10a. Track each individual card and use the
  normal graveyard departure pipeline, so triggers and the cast itself
  see the correct order.

Pinned Forge spells use bare `K:Delve`. In
`CostAdjustment.adjust` the payer chooses from the graveyard up to the
remaining generic mana. A separate effect which needs the identities
of those cards after payment needs its own implementation.
