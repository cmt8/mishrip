# D-596 — Copy each token that entered in one event

Comprehensive Rules effective November 6, 2026.
[CR 603.2c, 603.2g, 603.6a, 603.10](d112-zone-change-triggers.md),
[CR 111.12, 608.2h, 707.2–3](d229-copy-departed.md),
[CR 614.16](d542-mixed-token-creation.md).

- After entry replacements, identify tokens entering under an
  opponent's control in one event. When the ability says once
  each turn, its first trigger consumes that limit for this
  source regardless of subsequent resolution.
- This identifies specific permanents without targeting them.
  Determine each token's copiable values at resolution. If it
  left, use its last known copiable values. Keep these values
  on pending triggers as well as abilities on the stack. A token
  can leave during a state-based action before the trigger goes
  onto the stack.
- Create one tapped token copy of each in a single instruction.
  Counters and temporary increases to power are outside the
  copied values. Apply normal replacements to the creation
  event, including changes to its quantity. The resulting entry
  of one or more tokens can give one further trigger.

Invented games in `tests/forge_copy_token_group.rs`.
