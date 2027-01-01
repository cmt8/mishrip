# D-616 — Attacking a player with a group of creatures

Comprehensive Rules effective November 6, 2026.
[CR 508.1b,m, 508.3–4](d128-attackers.md),
[CR 508.5, 506.4](d308-attack-declaration-checks.md),
[CR 603.2c–d](614-doublers-603.2d-additional-triggers.md),
[Forge trigger fields](../forge/triggers-statics-replacements-keywords.md).

- A trigger for attacking a player checks each attacked player
  separately in the multiplayer declaration. Multiple creatures
  attacking the same player are a single group.
- Only actually declared attackers count. Creatures attacking a
  planeswalker do not attack its controller. Apply the creature
  filter and the minimum separately within each group.
- One trigger per qualifying group goes through the usual trigger
  queue. For an additional trigger from a matching attacking
  creature, test only creatures in the triggering group.

Invented games in the harness test forge_attack_each_player.rs.
