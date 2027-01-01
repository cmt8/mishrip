# D-2032 Cast a graveyard creature after a nonbattlefield arrival

See [CR 400.7, 404.1, 601.2 and 601.3e](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [once-per-turn graveyard permissions](d2108-graveyard-mill-permission.md).

- Use the proposed spell's creature type and the current graveyard
  object's turn and origin. A discard, a mill and a countered spell
  can qualify. An arrival from the battlefield never qualifies,
  including the return of a creature previously cast this way.
- Only the controller's own graveyard supplies cards. Use the
  permission once per source on its controller's turn. Normal costs,
  restrictions and timing still apply.
- D-250 correction. At the pinned Forge revision, [the affected zone
  includes all players](https://github.com/Card-Forge/forge/blob/3d5c95bcaa592f6df72538b63d5d2d890e46dbfd/forge-game/src/main/java/forge/game/Game.java#L678-L717).
  [The static ability](https://github.com/Card-Forge/forge/blob/3d5c95bcaa592f6df72538b63d5d2d890e46dbfd/forge-game/src/main/java/forge/game/staticability/StaticAbilityContinuous.java#L1116-L1128)
  filters that pool and grants permission to the controller. Neither
  [entry test](https://github.com/Card-Forge/forge/blob/3d5c95bcaa592f6df72538b63d5d2d890e46dbfd/forge-game/src/main/java/forge/game/card/CardProperty.java#L955-L985)
  implicitly checks the owner's identity. Restore the missing owner
  restriction only with the reviewed source and Oracle fingerprints.

Tests in `crates/harness/tests/forge_graveyard_arrival_permission.rs`.
