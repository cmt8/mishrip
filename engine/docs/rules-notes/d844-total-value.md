# D-844 Targets with a combined mana value limit

See [CR 115.3, 115.7d–e, 202.3, 608.2b, 707.10](d562-different-values.md),
[variable groups](d192-variable-targets.md) and
[reflexive triggers](d843-remember-roll.md).

* Choose a set of distinct targets for a single occurrence of
  the word target. The bound applies to the sum of their mana
  values. A separate maximum number of targets may apply. A
  card with mana value zero is legal even when the sum is at
  the limit. A player may choose none.
* Check card mana values in their current zone. An X in the
  mana cost of a card in a graveyard contributes zero. Use the
  trigger's remembered result or the printed limit.
* When changing targets of a copy, keep the number of targets
  fixed. Leave room for legal choices in later slots. An
  original target that is already illegal can stay unchanged.
  Recheck legality at resolution. A departed card does not stop
  remaining legal cards from moving together.
* Forge's TargetRestrictions reads MaxTotalTargetCMC separately
  from TargetMax. A count of all matching cards permits any number.
  GainControl determines whether the resolving ability's controller
  receives the permanents or each returns to its owner.
