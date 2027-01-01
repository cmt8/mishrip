# D-1604 Remember the creatures that dealt combat damage to each player

See [damage](d121-damage.md), [shared creature types](d1399-dying-creature-reveal.md)
and [CR 118.11–12, 120.9, 205.3m, 400.7, 510.2, 603.2c, 608.2h,
701.20, 701.21 and 702.73](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
effective 2026-11-06.

- For each combat damage event remember the distinct sources that
  actually dealt matching damage to that player. Another recipient,
  including one damaged in the same step, has a separate trigger.
- A later instruction referring to those creatures finds only those
  same battlefield objects. Changing controllers or losing flying
  does not change membership. A blinked permanent is a new object.
- A sacrifice is optional and restricted to permanents the chooser
  still controls and may sacrifice. Use the chosen permanent’s
  characteristics before the move, even when a replacement changes
  the destination. The sacrifice is a cost paid during resolution.
- Reveal until a creature card shares a creature type. An artifact
  subtype is insufficient. A creature with no creature types cannot
  match even with changeling. Put the match onto the battlefield
  through the normal replacement pipeline. Put remaining cards on
  the bottom in random order, including the whole library on a miss.

Tests in `crates/harness/tests/forge_combat_damage_sources.rs`.
