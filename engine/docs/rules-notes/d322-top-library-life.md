# D-322 — Playing the top card and paying life for spells

[CR 401.5 and 305.1–2](402-305-401.5-rules-about-players.md),
[CR 107.3b and 118.9](118.9-alternative-costs.md),
[CR 601.2 and 119.4](601-casting-602-activating-605-mana.md).

- A permission to play the top card applies to its controller and the
  current top card of that player's library. Obtain the permission
  from an active permanent. A separate ability lets the controller
  look at that card. During casting the new top card stays hidden until
  the cast is complete (401.5).
- Check the face being played. Playing a land this way uses a land
  play and observes normal land timing. Casting a spell this way
  requires paying life equal to its mana value as the alternative
  cost. Check timing, prohibitions and targets normally (601.3).
  Permission to cast the same card by another route is independent.
- CR 118.9a–d. Apply one alternative cost only. It replaces the mana
  cost, leaving the spell's own mana value intact. Apply additional
  costs and reductions normally. A generic mana reduction doesn't
  reduce life. In a printed mana cost an undefined X is zero on
  this route (107.3b). Hybrid and Phyrexian symbols still count toward
  mana value (202.3). A missing mana cost has mana value zero.
- CR 119.4. Positive life payments require enough life and the ability
  to pay it. The amount may equal the player's life total. Once the
  total cost is determined, payment is locked in (601.2f).

See [invented games](../../crates/harness/tests/forge_top_life.rs).
