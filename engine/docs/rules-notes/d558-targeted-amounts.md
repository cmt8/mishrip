# D-558 — The target's own power and mana value

See [base power and toughness](d119-base-pt.md),
[amounts at resolution](d261-multiple-amounts.md), and
[lasting effects](611.2-lasting-effects-615-prevention.md),
CR effective November 6, 2026.

* CR 608.2b,h. Use the legal target's characteristics as the
  instruction is applied. Read both halves of a change together.
  The target slot belongs to this instruction even when it also
  needs that object's power, toughness or mana value.
* [CR 107.1b](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
  613.4. A negative measured power gives zero for an ordinary +X/+X.
  Explicit doubling, tripling and setting to a specific value have
  different rules. An effect setting both stats to the target's mana
  value fixes a nonnegative base in layer 7b. Do not recompute either
  value as the target later changes.
* CR 611.2a,c. An indefinite animation follows the original object,
  while a temporary bonus expires at cleanup.

Forge PumpEffect and AnimateEffect calculate the two amounts before
applying the change. AbilityUtils obtains the measured card via the
spell ability's target choices.
