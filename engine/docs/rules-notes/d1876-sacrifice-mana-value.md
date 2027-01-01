# D-1876 Announcing X for a sacrifice and graveyard return

CR 107.3a, 202.3, 601.2b–h, 602.2b, 608.2b (2026-11-06).

- Announce X before choosing the target. A graveyard card with mana value zero
  supplies no possible X. A card of mana value one supplies zero, which still
  requires the sacrifice of one other creature with mana value zero.
- The target is a creature card in the activating player's graveyard. Retain
  only values that permit both a target and a full payment, including tapping
  the source. Use the existing restricted sacrifice planner for payment.
- Changing targets and resolving the ability check the announced X again.
  Losing the only target leaves costs paid.
- The importer checks the tap cost and selector, target zone and ownership,
  timing, exact offset and destination together. A different formula or
  additional effect remains blocked.
