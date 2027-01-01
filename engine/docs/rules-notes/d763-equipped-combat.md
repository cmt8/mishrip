# D-763 — Equipped creature blocking or blocked by a subtype

Comprehensive Rules effective November 6, 2026.
[CR 301.5](d191-attachment-status.md),
[CR 506.4, 509.1g–h](d202-combat-relations.md),
[CR 510.4, 702.7b–c](506-511-combat-keywords.md),
[Forge static abilities](../forge/triggers-statics-replacements-keywords.md).

- Check the creature the Equipment is actually attached to. If it
  is attacking, check the creatures currently blocking it. If it
  is blocking, check the attackers it currently blocks. Use the
  current subtypes of each other creature in combat.
- A creature stays blocked after its blockers leave. It stops
  being blocked by that specific creature. This can remove an
  ability as combat continues.
- First strike is checked when the combat damage step begins.
  Losing first strike after that step begins does not allow
  a creature to assign damage again in the next step.

Invented games in the harness test forge_equipped_combat.rs.
