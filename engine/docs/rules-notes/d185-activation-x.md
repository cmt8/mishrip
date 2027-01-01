# D-185 — X in activation costs

[Comprehensive Rules, effective 2026-11-06](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
See [additional payments](d172-optional-costs.md) for related timing.

- CR 107.3a, 107.3c, 107.3i, 107.3k, 601.2b. An undefined X in an activation cost
  is declared by its controller. A single declaration gives a value
  to each occurrence on that ability, including repeated mana symbols.
  A value fixed by the ability's text is a different case.
- CR 602.2a–b. Put the ability on the stack before choosing X, then
  follow the casting sequence in 601.2b–i. The activation cost serves
  as the mana cost. The ability has its own X, independent of the
  mana cost of its source.
- CR 601.2c, 601.2f–h. Choose targets after announcing X. Determine
  the total, activate mana abilities and pay the full cost including
  any nonmana parts. An X of zero can still have other costs.

Exercise this sequence with invented scripts in
`crates/harness/tests/forge_activation_x.rs`.
