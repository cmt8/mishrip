# D-576 — Power and toughness bonuses on a source and its host

See [CR 303.4m, 611.3, 613.4c, 702.103, 704.5f](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [bestow](d574-bestow.md).

* Apply each modification to the source and to the permanent it
  enchants. The same controller determines both quantities. The
  source has no power or toughness while it is a noncreature Aura.
* Reevaluate as permanents and graveyards change. Count creature
  cards in every graveyard for the corresponding expression. In
  separate bonuses for controlling creatures and controlling Auras,
  each applies independently. The source itself can contribute.
* A newly unattached creature receives the current bonus before the
  next check for zero toughness.

Forge expresses the two subjects with Card.Self,Card.EnchantedBy.
Both receive the same Count value.
