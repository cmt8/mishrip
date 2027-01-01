# D-348 — Optional matching sacrifices across opponents

Comprehensive Rules, November 6, 2026.
[CR 101.4, 608.2c–f](d115-for-each.md),
[CR 701.21a, 603.10a](d176-sacrifice.md),
[CR 608.2h](608-resolution.md), and
[CR 121.2](d113-each-player-draws.md).

- The ability's controller may sacrifice one eligible permanent.
  Only an actual sacrifice leads to the next instruction. Use the
  permanent's card types as it last existed on the battlefield,
  including types it had gained. A token can be sacrificed.
  A replacement changing the destination does not undo a sacrifice.
- Each opponent may then sacrifice one permanent sharing **any**
  card type with that permanent. Subtypes and supertypes do not
  suffice. An opponent with no eligible permanent cannot sacrifice.
  Collect decisions in APNAP order, showing the previous public
  choices. Move the selected permanents simultaneously.
- Determine who did not sacrifice using the controllers of the
  actual sacrifices, before they moved. Apply all life losses
  together, then the ability's controller draws one card at a time
  based on that same count. Preventing a loss does not change the
  number who did not sacrifice. Triggers wait until resolution ends.

[Forge effects](../forge/effects.md) §§18, 34 and the
[filter grammar](../forge/script-format.md) §4 describe the
two scopes of remembered objects. Match the first sacrifice's types,
then check the sacrifice made by *each* opponent. Do not enlarge the
matching type set as opponents choose.

Tests in `tests/forge_matching_sacrifices.rs`.
