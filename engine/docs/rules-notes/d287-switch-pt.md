# D-287 — Switching power and toughness

See [CR 613.1, 613.4b–d and its examples](613-layers.md)
and [CR 611.2a–c](611.2-lasting-effects-615-prevention.md).

> 613.4d Layer 7d: Effects that switch a creature’s power and toughness are applied. […]

- A switch is a continuous effect in the final power/toughness sublayer.
  It does not take a snapshot or grant an ability. Earlier sublayers
  set power and toughness, then apply modifications and counters. This
  order applies even to changes made after the switch began.
- Apply every switch once. Two overlapping switches cancel while both
  apply. Losing abilities does not remove either effect. A switch with
  a duration expires normally.
- A resolving instruction changes its original set of permanents.
  Creatures that enter later are unaffected. A creature changing zones
  is a new object (CR 400.7). A card in hand or in the graveyard does
  not enter the affected set just because it has power and toughness.

Invented games in [forge_switch_pt.rs](../../crates/harness/tests/forge_switch_pt.rs).
