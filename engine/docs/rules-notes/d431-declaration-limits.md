# D-431 — Limits on declarations of attacks and blocks

See [declaration legality](508.1cd-509.1bc-701.15-requirements.md),
and [Comprehensive Rules effective November 6, 2026](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

* CR 508.1c–d. An upper bound applies before maximizing attack
  requirements. With room for only one attacker, the player
  must choose a creature with a requirement over one without,
  if able. They need not pay a cost to attack. A creature unable
  to attack alone cannot be declared under a one-attacker cap.
* CR 802.3a. A general restriction applies to the entire attack.
  A restriction on attacking a particular player counts only
  attacks on that player. Attacking a planeswalker they control
  uses no part of the allowance for attacking them.
* CR 509.1b–c, 702.111b. Apply the total cap on blockers alongside
  each attacker's own limits. Under a cap of one blocker, menace
  rules out blocking even if the defending player has several
  creatures that must block if able.
* CR 802.4–4b. Each defending player declares blockers in APNAP
  order. Evaluate a player's declaration independently of other
  players' attackers and blockers.
* CR 508.4. A permanent put onto the battlefield attacking was
  never declared. The upper bound does not prevent this.

Forge StaticAbilityAttackRestrict.java handles the entire declaration
separately from restrictions naming a defender. Both it and
StaticAbilityBlockRestrict.java take the lowest applicable maximum.
