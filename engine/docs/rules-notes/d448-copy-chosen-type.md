# D-448 — Copying a spell of a chosen creature type

Comprehensive Rules effective November 6, 2026.
[CR 707.10 and 707.10c](707-spell-copies.md),
[CR 603.2, 603.3 and 603.6](603-triggered-abilities.md),
[CR 608.2b,h](608-resolution.md) and
[Forge CopySpellAbility](../forge/effects.md).

- CR 607.2d. The entering permanent's linked choice supplies
  the creature type for its spell filter. Check the spell on
  the stack. Kindred spells can possess creature types without
  being creature spells.
- Copy the triggering spell with its original choices. A copy
  instruction only allows changing targets when the rules text
  explicitly grants that option. A conflicting script flag on a
  direct chosen-type copy must not create the option.
- Do not cast the copy. A permanent spell copy resolves as a
  token. If the original has left the stack before the copy
  trigger resolves, use its last known stack information.

Invented games in `tests/forge_copy_chosen_type.rs`.
