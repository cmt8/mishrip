# D-389 — A spell is countered

Comprehensive Rules effective November 6, 2026.
[CR 701.6a–b, 113.1c](d107-counter-ability.md),
[CR 101.2, 614.17](614-doublers-603.2d-additional-triggers.md),
[CR 603.2, 603.2g and 603.3](603-triggered-abilities.md),
[CR 608.2b](608-resolution.md),
[CR 707.10 and 707.12](707-spell-copies.md) and
[Forge Countered](../forge/triggers-statics-replacements-keywords.md).

- Only a successful counter supplies the event. A spell leaving
  the stack because it has no legal targets was not countered.
  A counter attempt on an uncounterable spell supplies no event.
  A different destination for a countered spell leaves the event
  intact.
- A spell countered by a spell or ability you control uses the
  controller of the resolving effect. It can be your own spell.
  Countering an ability is a different event.
- A trigger watching a spell **you cast** checks the actual caster
  of the countered spell. A spell copy put directly on the stack
  was never cast, but can still be countered.
- Queue triggers while resolving the countering instruction.
  Put them on the stack only after that resolution. Optional
  payment or action choices happen as those triggers resolve.

Invented games in `tests/forge_spells_countered.rs`.
