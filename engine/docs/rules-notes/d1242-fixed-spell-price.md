# D-1242 — A permanent offering a fixed price for spells

[CR 107.3b, 118.6, 118.8–9, 202.3, 601.2b,f–h, 601.3, 608.2g,
611.3b, 903.8](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
(effective November 6, 2026), [Duskmourn release notes](https://magic.wizards.com/en/news/feature/duskmourn-house-of-horror-release-notes),
[limited prices](d517-limited-price.md) and [type prices](d880-type-price.md).

- A battlefield permanent can let its controller pay one stated
  mana cost for spells they cast. This option remains available
  throughout the turn while that ability applies. Casting the
  permanent itself does not automatically grant this option.
- Establish the timing, zone and chosen face independently. A spell
  without a mana cost may be cast for an alternative price. A cast
  instructed to use another alternative cost cannot use this one.
- A fixed price sets a variable X in the replaced mana cost to zero.
  Retain additional costs, cost increases including commander tax,
  and applicable reductions. Use the printed mana cost to determine
  mana value. Pay the announced price through the usual mana system.

Invented games in `tests/forge_fixed_spell_price.rs`.
