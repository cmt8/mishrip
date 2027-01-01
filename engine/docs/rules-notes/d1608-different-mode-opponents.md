# D-1608 Choose one or more modes with distinct opponent targets

See [different players for paired modes](d1036-different-mode-players.md)
and CR 115.7, 601.2b–c, 603.3c–d, 608.2b–c, 700.2 and 707.10.

- Choose at least one mode as the trigger goes on the stack. Limit
  the number to both the number of modes and the number of legal
  opponents. Remove the trigger if none can be targeted. A sacrifice
  mode targeting an opponent can be chosen even when that opponent
  has nothing eligible to sacrifice.
- Each chosen mode targets a different opponent. Copies keep their
  modes. For a change of targets, a player can move from a later slot
  if another player is available there. Keep an illegal target when
  permitted, without using that exception to duplicate a player.
- Resolve the chosen modes in printed order. An illegal target is
  skipped. A later hand size is measured upon resolution.

Tests in `crates/harness/tests/forge_different_mode_opponents.rs`.
