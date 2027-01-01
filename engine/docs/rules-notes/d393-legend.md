# D-393 — Exemptions from the legend rule and copied partner

[Comprehensive Rules effective 2026-11-06](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
See [state-based actions](704-sba.md), [copy effects](707-copies.md),
[partner](d221-partner.md) and [continuous effects](613-layers.md).

* CR 101.1, 201.2a, 704.3 and 704.5j. Check the exception on
  each permanent using current characteristics when state-based
  actions are checked. Only nonexempt legendary permanents of
  one controller with a common name form a group. The exception
  leaves the supertype unchanged. It doesn't stop other checks.
* CR 109.5, 611.3a and 613.1. Read active abilities and current
  controllers. An ability that is lost ceases to grant its exception.
  If an ability's source leaves during one batch of state-based
  actions, check again in the next batch.
* CR 707.2, 707.5, 707.9a. Abilities added in an exception to a
  copy effect are part of its copiable characteristics. Apply other
  effects to the resulting characteristics normally.
* CR 702.124a–g and 903.3. Partner modifies deck construction.
  Copying a creature with partner during a game does not change
  which cards were designated as commanders or make a new
  commander. Retain the ability on the copy for later copies.

Forge's StaticAbilityIgnoreLegendRule.java checks ValidCard on
each candidate, with no filter matching everything. Clone's
AddStaticAbilities and AddKeywords supply the copied exceptions.
