# D-200 — Interchangeable printing names

[Comprehensive Rules, effective 2026-11-06](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

- CR 201.3, 201.3a–c. Some different English names denote the same
  card. Treat these as one name in rules, effects, deck construction
  and format legality. The same card's other face is still a separate
  face, unavailable as a standalone deck entry.
- CR 903.5b. Commander singleton deck checks apply across both
  printings. Resolve both names to one catalog definition before
  validating the deck.

The pinned Forge reader in CardRules.java applies each Variant line to
a separate face inheriting the base face. The UniversesWithin variant
may supply a FlavorName for display. Accept only this name field, once
per face. Other functional variant lines must still block compilation.
See [Forge script format](../forge/script-format.md) and the invented
fixtures in the parser, library and game tests.
