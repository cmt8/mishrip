# D-1624 A resolving spell can return transformed

See [casting](601-casting-602-activating-605-mana.md),
[Sagas](715-sagas.md) and the [Comprehensive Rules](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

- CR 601.2a, 608.2c,n and 702.34. A cast from any graveyard
  qualifies even when a different permission paid for it. A copy of
  a spell that was not cast does not qualify. Flashback still exiles
  the spell if it is countered, without carrying out its instructions.
- CR 400.7j, 712.11a–b. The spell leaves the stack during resolution.
  Only its new object in exile may enter transformed. It enters
  under its owner's control. A spell copy cannot supply the card.
- CR 122.1h, 614.12 and 715.3. Put the finality counter on the
  entering permanent. Also apply its normal entry instructions,
  including an initial lore counter on a Saga. A later move to a
  graveyard from the battlefield is replaced by exile while that
  finality counter remains.

Tests in `crates/harness/tests/forge_transformed_spell_return.rs`.
