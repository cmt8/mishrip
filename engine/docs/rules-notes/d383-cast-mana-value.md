# D-383 — Mana value compared with the source at cast time

Comprehensive Rules effective November 6, 2026.
[CR 202.3, 202.3e and 707.10](d204-spell-mana-value.md),
[CR 601.2i](601-casting-602-activating-605-mana.md),
[CR 603.2, 603.4 and 603.10](603-triggered-abilities.md),
[CR 613.1 and 613.4](613-layers.md),
[CR 122.1](122-counters.md) and
[Forge filters and quantities](../forge/script-format.md) §§5–6.

- Test the spell as cast. Count each X in the mana cost of the
  spell on the stack. Additional costs and reductions do not
  change its mana value. Putting a copy directly onto the stack
  does not count as casting.
- For a comparison within the trigger event, check the source
  permanent's power or the number of counters of the specified
  kind on it once, when casting finishes. Use current signed
  power after continuous effects (CR 107.1b). Zero and negative
  power both exclude every spell from a strict lower-than test.
  Only zero can equal a spell's mana value of zero.
- Removing the source or changing the comparison value after
  the cast cannot undo a trigger. The spell's mana value at
  that event remains available even if the spell later leaves
  the stack. An intervening “if” would require a separate check
  at resolution. Do not admit it as a simple event filter.

Invented scripts in `tests/forge_cast_mana_value.rs`.
