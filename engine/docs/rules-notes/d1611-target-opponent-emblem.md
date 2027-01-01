# D-1611 Give an emblem to one targeted opponent

See [opponent emblems](d1363-opponent-emblems.md), CR 114.2–4,
115.1c, 603.2, 608.2b and 800.4a.

- Choose an opponent when activating the ability. A legal target is
  required even if the emblem only has an untargeted trigger. Check
  legality again as the ability resolves.
- The target owns and controls the emblem. An emblem's references to
  “you” refer to that player. The emblem survives the departure of the
  original planeswalker or the activating player.
- A trigger watching a player draw watches each card drawn by any
  player, including the recipient. A replaced draw is not a draw.

Tests in `crates/harness/tests/forge_target_opponent_emblem.rs`.
