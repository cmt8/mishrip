# D-273 — Changing combat damage assignment

Comprehensive Rules effective November 6, 2026. See the extracts in
[combat damage](506-511-combat-keywords.md), [continuous effects](613-layers.md),
[lasting effects and prevention](611.2-lasting-effects-615-prevention.md)
and [optional costs](601-casting-602-activating-605-mana.md).
Tests in `crates/harness/tests/forge_combat_assignment.rs`.

- CR 510.1a–e, 613.11. Determine assignment for each attacker and
  blocker from its current characteristics. A rule using toughness
  uses the full current toughness, unaffected by marked damage.
  Power stays unchanged for other purposes. Zero or less assigns no
  damage. A prohibition on assigning damage also leaves nothing to
  assign when a toughness-based rule would apply.
- CR 510.4, 702.4b, 702.7b. First and double strike still determine
  the combat damage steps. Check assignment anew in each step. A
  creature assigning nothing in the first step still had first strike.
- CR 702.19b, 510.2, 615.1. The existing lethal-damage and trample
  checks use the new assignment total. Only assigned damage is dealt,
  so effects that modify or prevent damage have no damage to modify
  when the creature assigns none.
- CR 118.12, 611.2a–c, 400.7. An optional cost during resolution
  depends on the player's decision. A temporary rule for its source
  or for the object chosen by the effect stops applying to that
  creature once it becomes a new object. It never changes noncombat
  damage dealt by the same source.
- CR 118.3, 118.12, 608.2b–d, [702.12b](701-regenerate.md).
  An illegal sole target prevents resolution. Destroying an indestructible
  permanent can't be chosen as a payment. For a legal payment, follow
  through even when the damage is zero or prevented, or an event is
  replaced. Check the actual source of noncombat damage independently
  from the object whose power sets its amount.
