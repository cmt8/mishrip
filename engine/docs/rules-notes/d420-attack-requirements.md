# D-420 — Conditional and player-specific attack requirements

CR effective November 6, 2026. See [requirements and goad](508.1cd-509.1bc-701.15-requirements.md),
[attack costs](508.1g-j-509.1d-f-costs-to-attack.md),
[lasting effects](611.2-lasting-effects-615-prevention.md) and
[combat conditions](d271-combat-conditions.md).

* CR 508.1c–d. A requirement to attack if able and a requirement
  to attack a player other than a given player if able are two
  separate requirements. Score any attack for the first. Score only
  an attack on one of those players for the second. An attack on
  their planeswalker does not count for the latter. Maximize the
  total while respecting restrictions and optional payments.
* CR 701.15b–d. The same pair can arise through goad. A rule merely
  imposing these requirements gives no goaded designation. Count
  separate rules independently even if a single player controls
  several of them or also goads the same permanent.
* CR 611.2c, 611.3a. Reevaluate affected attackers and static
  conditions with the current game state at each declaration. A
  lasting effect that changes these rules can apply to creatures
  that entered after it began. Use the controller of the effect
  as the reference for you, even after the source leaves play.

Forge's StaticAbilityMustAttack.java checks the ability's conditions
and ValidCreature before evaluating any MustAttack parameter. An
omitted parameter imposes the general attack requirement.
