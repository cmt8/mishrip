# D-1623 Cast spells linked to an earlier chapter

See [chapter abilities](715-sagas.md), [the Comprehensive Rules](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [casting spells](601-casting-602-activating-605-mana.md).

- CR 715.2, 607.2a and 607.3. The player resolving the chapter
  chooses a qualifying card in each graveyard where possible. A
  separate chapter refers only to cards still in exile from this
  Saga's linked ability. A later return to exile makes a new
  object (CR 400.7). Leaving the battlefield does not cancel a
  chapter ability already on the stack (CR 113.7a).
- CR 608.2c,g and 601.3e. Produce the mana first. Then the player
  may cast one qualifying spell, including a sorcery. Check the
  proposed spell face, normal requirements and payment. Unused
  mana remains in the pool with its original type.
- CR 106.6 and 609.4. The permission to spend mana as any type
  applies only to that cast. It neither pays additional costs
  for free nor permits otherwise restricted mana.

Tests in `crates/harness/tests/forge_linked_chapter_casts.rs`.
