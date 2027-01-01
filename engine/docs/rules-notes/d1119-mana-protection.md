# D-1119 — Apply protection thresholds to the source’s mana value

[Comprehensive Rules, November 6, 2026](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
107.3, 202.3, 601.2b–c, 608.2b, 608.2h, 702.16a–f, 707.10.
See [D-108](d108-protection.md) and [D-442](d442-target-life.md).

* Check the spell itself, the source of an ability, the source of
  damage, the attaching object or the blocker. Compare mana value,
  including both endpoints of “or less” and “or greater”. The amount
  paid including discounts and activation costs is irrelevant. Check
  a departed source through its last known characteristics.
* An X in a mana cost counts once per symbol using the announced
  value on the stack and counts as zero elsewhere. A card with no
  mana cost normally has mana value zero. Apply the existing special
  rules for copied, transformed and split cards.
* Casting requires a legal combination of modes, X, targets and
  payment. When mana value varies with X, a protection threshold can
  change the legal set. Before X, include potential targets from
  each range. In the payment planner, check each candidate X with
  that projected value before offering it. Use the actual stack X for
  target selection and resolution. A free alternative fixing X to zero
  cannot evade protection.

Invented games in `tests/forge_mana_protection.rs`.
