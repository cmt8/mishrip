# D-386 — The caster's zone and playing cards from exile

Comprehensive Rules effective November 6, 2026.
[CR 601.2a, 601.2i](d175-cast-zones.md),
[CR 707.10, 707.12](707-spell-copies.md),
[CR 723.3a–c](d241-prepare.md),
[land plays](d381-land-play-triggers.md) and
[Forge cast properties](../forge/script-format.md) §5.

- “Their hand” means the hand of the player casting the spell.
  A trigger's controller can be a different player. Preserve
  the actual origin and caster as the spell is announced. Do
  not infer either from the current controller of a permanent.
- Distinguish casting a **card** from casting a copy of a card.
  A prepared spell illustrates the difference. Its copy in exile
  can be cast and can trigger abilities watching spell casts from
  exile, but it is not a card played from exile. Retain this
  distinction in cast history even after the copy disappears.
- A spell copy placed directly on the stack is never cast. A land
  played from exile is a separate way to play a card from there.
  Each action supplies only its own event. Putting a land into
  play by an effect does not satisfy either alternative.

Invented games in `tests/forge_caster_zone.rs`.
