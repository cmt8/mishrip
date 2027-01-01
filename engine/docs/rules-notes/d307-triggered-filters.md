# D-307 — Tests of the triggering permanent

Comprehensive Rules, November 6, 2026. See [603](603-triggered-abilities.md),
[608](608-resolution.md), [combat](506-511-combat-keywords.md) and
[departure counters](d218-departed-counters.md).
Tests in `crates/harness/tests/forge_triggered_filters.rs`.

- CR 603.2c, 603.6a, 608.2c, 608.2h. A trigger can refer to the
  individual entering permanent or attacker. At resolution, test
  the current object or its last known characteristics. A single
  object satisfying both alternatives still contributes only one.
- CR 400.7, 603.6c, 603.10a. For a trigger about a permanent that
  left, test the object as it last existed on the battlefield.
  Its card's characteristics in its new zone cannot answer the test.
- CR 506.4, 508.4, 511.3. A creature can be attacking without having
  been declared. Check its combat status just before departure.
  A creature which attacked earlier does not remain an attacker
  after removal from combat or the end of combat.
