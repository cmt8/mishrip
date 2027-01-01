# D-1114 — Boost a source only after damage to the specified subtype

[Comprehensive Rules, November 6, 2026](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
113.7a, 115.10, 120.1, 120.4, 120.8, 400.7, 603.2c, 608.2c, 608.2h,
613.4c, 614.6, 704.4, 704.5g.
See [D-1098](d1098-damaged-deaths.md).

* Each other creature entering under your control triggers separately.
  This does not target the creature, which must still be on the
  battlefield and able to take damage. A card that left and came back
  is a different object. The source can deal damage after leaving.
* Check the actual recipient of positive damage after redirection and
  prevention. A matching damaged permanent still counts when the damage
  is lethal. State-based actions wait until resolution finishes.
* The single-recipient Forge comparison is read as an existential test
  when the wording is “if a [subtype] is dealt damage this way”.
  Check the subtype itself. The source gets its own temporary power
  modifier only if it is still the same permanent. Each resolution
  uses a separate list of damaged objects.

Invented games in `tests/forge_entrant_damage.rs`.
