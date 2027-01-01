# D-2038 Copy a targeted creature exiled by a paired ability

See [CR 400.7, 607.2a, 607.3, 607.5, 608.2b, 707.2, 707.8a and 707.9b–d](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

- Exiling a card from a graveyard can supply a link to another
  printed ability. A later activation targets one matching face-up
  creature card still in exile. Additional activations may have
  supplied more choices. Copying leaves the card in exile.
- Check that link both at activation and on resolution. The source
  may have left after activation. Its returned version and a second
  copy on the battlefield have separate links. If the targeted card
  leaves exile the new object cannot substitute.
- A copy exception can specify a creature type and no other card
  types or subtypes. Keep supertypes. Set the specified color,
  power, toughness and keywords as part of the copiable values.
  Remove characteristic-defining abilities for the replaced values.
  Token copies of double-faced cards have both faces.

Tests in `crates/harness/tests/forge_copy_linked_creature.rs`.
