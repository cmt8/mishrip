# D-1616 Choose a graveyard spell after surveilling

See [CR 701.25](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [the existing graveyard allowance](d1568-target-graveyard-permission.md).

- CR 608.2c–d and 609.3. Finish surveilling before choosing. The
  controller must choose one instant or sorcery card in their graveyard
  if possible. The spell being resolved is still on the stack. The
  choice does not target, move or reorder any cards.
- CR 400.7, 601.2, 611.2a,c. The permission remembers that particular
  object through the current turn. Usual costs, timing and prohibitions
  apply. It cannot cast a different card or a later incarnation.
- CR 614.1, 614.6. Exile the spell cast under this permission if it
  would go to the graveyard, including on a counter. Another destination
  remains unchanged.

Tests in `crates/harness/tests/forge_chosen_graveyard_spell.rs`.
