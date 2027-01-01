# D-599 — Pay to copy an activated ability

Comprehensive Rules effective November 6, 2026.
[CR 601.2i, 602.2a–b, 605.1a, 605.3](601-casting-602-activating-605-mana.md),
[CR 603.2, 603.3](603-triggered-abilities.md),
[CR 118.12, 608.2](608-resolution.md),
[CR 707.10, 707.10c](707-copies.md).

- Finish activating the ability, including all its costs and
  replacements, before checking triggers. A source sacrificed
  to pay those costs has left. The activated ability is still
  on the stack. Mana abilities use their own immediate path.
- Bind the trigger to the ability on the stack. A player decides
  whether to pay as this trigger resolves. Abilities that trigger
  and copies placed on the stack are not activations.
- Use the original as it exists on the stack or, if countered,
  its last known information (CR 608.2h). Copy its decisions and
  any values it records for costs. A copy requires
  no further activation cost. Allow its controller to keep or
  change legal targets according to the normal copy procedure.

Invented games in `tests/forge_copy_activation.rs`.
