# D-795 — Conditional payment to avoid a counter

See [CR 118.12, 608.2b–d,h, 701.6](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

* Choose one matching spell. Check its legality before determining
  any instructions on resolution. The power threshold is an
  instruction condition, independent of target legality.
* Count creatures the countering spell's controller currently
  controls using their current power. If the threshold is met,
  counter the targeted spell. Otherwise only the targeted spell's
  controller may pay, and only if able. Do not check the threshold
  a second time after that payment.
* Forge AbilityUtils handles UnlessCost after checking an
  instruction's conditions. Combine the complementary EQ0 and
  GE1 instructions only when both conditions count the same
  creatures and the second counter refers to the original target.
