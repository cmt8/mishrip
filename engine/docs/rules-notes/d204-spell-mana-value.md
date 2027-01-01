# D-204 — The mana value of a triggering spell

Rules effective November 6, 2026. See [mana value](d171-cascade.md),
[CR 707.10 and 608.2h](707-spell-copies.md), [casting](601-casting-602-activating-605-mana.md),
[Forge expressions](../forge/script-format.md) §6 and
[Forge spell triggers](../forge/triggers-statics-replacements-keywords.md).
Invented games in `crates/harness/tests/forge_spell_mana_value.rs`.

> 202.3. The mana value of an object is a number equal to the total amount of mana in its mana cost, regardless of color.

> 202.3e When calculating the mana value of an object with an {X} in its mana cost, X is treated as 0 while the object is not on the stack, and X is treated as the number chosen for it while the object is on the stack.

> 707.10. […] A copy of a spell or ability copies both the characteristics of the spell or ability and all decisions made for it, including modes, targets, the value of X, and additional or alternative costs. […]

- CR 601.2b, 601.2f, 601.2i. Use the spell actually cast, including
  the chosen spell face and the value of each X in the mana cost.
  Additional costs, reductions and the amount of mana actually paid
  don't set its mana value.
- CR 608.2h. If an earlier instruction or another spell counters the
  triggering spell, use its mana value as it last existed on the stack.
  The card in another zone can have a different mana value.
- CR 707.10. A spell copy triggers a cast-or-copy ability once. It
  doesn't trigger an ability that watches only casts. A copied
  triggered ability still refers to the original triggering spell.
  Keep this spell's mana value independent of the count of earlier
  spells this turn.
- CR 608.2b,h. The same information can come from the one spell
  targeted by a counter instruction. Forge's `RememberCounteredCMC`
  records the value before the attempt, including when the spell
  can't be countered. Use the saved target's characteristics after
  a successful counter. An illegal sole target stops resolution.
