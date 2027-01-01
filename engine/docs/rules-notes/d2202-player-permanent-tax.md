# D-2202 — One targeting tax for a player and their permanents

See [targeting costs](d884-target-taxes.md), particularly
[CR 109.2, 109.5, 115, 601.2c, 601.2f–h and 613.1f](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

* The group is the static ability's controller together with each
  permanent that player currently controls, including lands and the
  source itself. Exclude cards in other zones.
* A spell an opponent casts pays the increase once if any of its
  targets are in the group. Selecting both the player and a permanent
  incurs one increase. A separately granted ability adds its own cost.
  A tax restricted to spells leaves activated abilities alone.
* An ability granted by a choice as the enchantment enters functions
  only for the corresponding choice. Test this through a real entry
  decision and evaluate the tax through the current layer walk.
