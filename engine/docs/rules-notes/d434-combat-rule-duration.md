# D-434 — Combat rules from resolving abilities

Rules effective November 6, 2026. See
[duration](d216-pump-duration.md),
[requirements](508.1cd-509.1bc-701.15-requirements.md) and
[limits on declarations](d431-declaration-limits.md).

* CR 113.7a, 611.2a. An attack trigger that creates a rule
  for this combat works even if the triggering source has left
  before it resolves. The rule expires as the end of combat step
  ends, before any later combat.
* CR 611.2c, 400.7. A rule about one or more remembered permanents
  applies only to those objects, including copies made by a token
  multiplier as part of the same creation event. Tokens entering
  later do not inherit that requirement.
* CR 508.1c–d and 509.1b–c. Apply a declaration rule in that
  declaration. Check a source's tapped status at that time
  for a conditional static restriction. A combat rule about all
  opponents is independent of the source's status.
* CR 802.4b. A restriction on how many creatures each opponent
  may block with is checked per defending player.

Forge EffectEffect.java separates remembered objects, carried
static abilities and their duration. StaticAbilityBlockRestrict.java
checks the actual defending player for each declaration.
