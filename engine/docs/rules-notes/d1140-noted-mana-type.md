# D-1140 Remembering the type paid to charge a permanent

See [CR 106.1b, 106.5, 106.7, 400.7, 602.2, 605.2, 607, 608.2c and 707.2](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and the [2008-10-01 rulings on Jeweled Amulet](https://www.mtg.wtf/card/mbc/75/Jeweled-Amulet).

* The activated ability costs one generic mana and a tap. Capture
  the type actually paid, including colorless. The instruction
  noting that type comes after placing the counter, on resolution.
  A countered activation makes no note.
* The permanent keeps the last type noted by its linked ability,
  independent of how many counters it has or where they came from.
  A later successful note overwrites the earlier one. Leaving and
  returning creates a new object with no note. Copying the
  permanent does not copy the note.
* The second ability is a mana ability even with no note. It
  still taps and removes the counter but produces no mana. A
  payment plan must never count unnoted output. A known type
  creates one new unit, without carrying spending restrictions
  or other properties of the mana which paid for the counter.

Require the matching pair of Forge records with the same counter
kind and the initial zero-counter activation guard. Exercise both
abilities, external counters, saves and different mana types in
`forge_noted_mana.rs`.
