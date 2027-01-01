# D-232. Reductions to activation costs

Comprehensive Rules effective 2026-11-06. See
[announcing abilities](601-casting-602-activating-605-mana.md),
[generic reductions](508-701-attack-triggers-keyword-actions.md),
[mana abilities](605-mana-abilities-costs-and-yields.md),
[Phyrexian symbols](d139-phyrexian-mana.md),
[equip](d114-attach.md) and [cycling](702.29-cycling-113.6-ability-zones.md).

* **113.6, 602.1, 605.1a, 605.3.** Reductions from a permanent
  use its current abilities. A reduction for activated abilities
  applies to activated mana abilities too. Such an ability resolves
  immediately, and its source must still be eligible and its costs
  payable at that point.
* **702.6a,c, 702.29a,f.** Equip has a single target subject to its
  own restrictions. An instruction to attach can occur outside equip.
  Similarly a cost that discards the card can occur outside cycling.
  Typecycling is cycling.
* **118.3, 118.7a, 602.2b, 601.2b–h.** Plan announcements including X,
  optional payments of life for Phyrexian symbols and choices of target.
  Reductions that depend on the chosen target require a legal path to
  that target. Lock the price before any mana abilities. Generic discounts
  cannot pay colored or colorless symbols. When a discount has a one-mana
  minimum, count every remaining mana symbol, including those with a
  required type. It cannot make a free ability more expensive. Apply
  limited discounts before unrestricted reductions for the lowest price.
* **109.2, 109.4, 903.3.** A reference to a permanent uses its current
  characteristics and controller. For graveyard cards check zone and
  owner instead. A commander remains a commander through zone changes.
* **708.2, 708.4.** A spell cast face down uses the characteristics of
  that face for reductions. See [face down](d223-face-down-effects.md).

Invented examples exercise these cases in forge_ability_reductions.rs.
