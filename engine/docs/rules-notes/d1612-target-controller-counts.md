# D-1612 Count permanents controlled by a targeted player

See [targeted player counts](d1020-target-player-counts.md) and CR
107.3, 119.3, 121.2, 601.2c, 608.2b–c and 608.2h.

- Require one unambiguous player target. The player can supply a
  count when the caster draws the cards or when the targeted player
  receives the effect.
- Use current control, including tokens and stolen permanents, when
  measuring the battlefield. Apply tapped and nonbasic restrictions
  to those permanents. Do not count a permanent twice.
- If the target is illegal on resolution, none of the spell’s
  instructions happen. Otherwise count before life loss and subsequent
  destruction. Destruction still happens if the measured count is zero.

Tests in `crates/harness/tests/forge_target_controller_counts.rs`.
