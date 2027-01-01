# D-426 — Keyword grants to newly created tokens

Rules effective November 6, 2026. See [token creation](d113-created-tokens.md),
[continuous effects](611.2-lasting-effects-615-prevention.md),
[copy effects](707-copies.md) and [replacements](614-doublers-603.2d-additional-triggers.md).

* CR 111.2–3, 608.2c, 614.6. Resolve the token creation first.
  Account for the actual tokens produced after any replacements.
  The next instruction can grant abilities to that set of tokens.
* CR 611.2a,c, 613.1f and 707.2. This grant affects only the
  created objects. Apply it in the ability layer. A copy of a token
  has its copiable values without the grant.
* CR 702.10 and 514.2. A creature with haste may attack the turn
  it enters. A grant until end of turn wears off during cleanup.
  Keep a grant with no stated duration while the token stays in
  play. A delayed instruction for the next end step is independent
  of the duration of the grant.

Forge TokenEffectBase.java applies PumpKeywords after moving the
tokens onto the battlefield. Its addPumpUntil schedules removal only
when a duration is present. Token creation and CopyPermanent have
distinct supported parameter sets.
