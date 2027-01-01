# D-919 Add a permanent’s current power or counter count to damage

See [CR 107.1b, 120.4, 120.8, 122.1, 614.1a, 614.5 and 616.1](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and the [Marvel Super Heroes release notes](https://magic.wizards.com/en/news/feature/marvel-super-heroes-release-notes).

- Resolve the value when the replacement applies to a source's damage
  to one recipient. Use the current number of counters of the named
  kind, including counters added or removed since entry. For power, use
  the current characteristics, including power modifications. Include
  a negative power in the sum before flooring the final damage at zero.
- The ability modifies the damage of the original source. It deals no
  damage of its own. No event exists to modify if the proposed damage
  is zero or has already been prevented in full.
- The damaged player or the recipient's controller orders competing
  effects. The affected player can double the original amount and then
  add to it or add before doubling. A later application of the same
  replacement instance to that event is forbidden.
- Restrict Forge's `ReplaceCount$DamageAmount/Plus.<variable>` to a
  direct reference to `Count$CardPower` or `Count$CardCounters.<kind>`
  on a battlefield source. Temporary effects with a chosen number and
  other calculations retain their blockers.
