# D-462 — Match specified names in selectors

[CR 109.3, 201.1–3, 400.7, 607–608, 707.2](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
See also [interchangeable names](d200-printing-names.md) and
[counting objects](d135-counting.md).

- Test the current name of each object, including copiable values
  and name-setting effects. No name cannot match a specified name.
  Keep ownership, zone, type and other qualifications on the same
  alternative. Evaluate a count when the effect calls for it.
- In Forge's CardProperty.java the literal after `named` uses a semicolon
  for a comma and an underscore for a space. This is distinct from a
  chosen name or a reference to the source. Two simultaneous name
  tests cannot be expressed as alternatives in a single selector.
- A spell that counts cards in graveyards is still on the stack when
  the instruction is carried out. Searches use ordinary reveal, hidden
  information, failure to find, and shuffle behavior.

The input review found two self-name counts missing ownership in
graveyards, and a static effect subtracting one instead of excluding
the source. Use D-250 field corrections only for the reviewed file
and wording pairs. Keep an owner/controller mismatch in a shuffle
and reveal sequence blocked. A search for up to the number of
matching cards in one's own library can use library size as a public
upper bound when the filters coincide and nothing else reads X.
