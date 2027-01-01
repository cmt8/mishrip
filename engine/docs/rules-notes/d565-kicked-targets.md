# D-565 — Kicker changes the targeting instruction

See [kicker](d178-kicker.md), [copies](707-spell-copies.md),
[phasing](d108-phasing.md) and [resolution](608-resolution.md).

* CR 601.2b–c,f–h, 702.33. Announce the optional payment before
  choosing targets. The targeting requirements of an instruction
  replaced by kicking the spell do not apply to the kicked spell.
  Check that the chosen path has legal targets and is affordable,
  including life required by those targets.
* CR 707.10. Copy the kicker decision. New targets must meet the
  targeting requirements of the selected path. The copy's controller
  has no choice about paying kicker.
* CR 608.2b,c, 702.26. Recheck only the chosen targets before
  resolution. When the player is targeted, their creatures need
  not themselves be legal targets. Phase out the set simultaneously,
  with attached permanents.

Forge AbilityUtils evaluates Count$Kicked based on the casting
choice. TargetMin and TargetMax can both resolve to zero, or the
upper bound can refer to an expression counting all legal objects.
