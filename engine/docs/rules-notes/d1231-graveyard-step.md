# D-1231 — Returning a card from the graveyard as a step begins

Comprehensive Rules effective November 6, 2026.
See [CR 113.6m and 400.7](d444-graveyard-entry.md), [CR 603.2b,
603.3a, 603.4, 603.5 and 513.1a](603-triggered-abilities.md)
and [CR 608.2c,d,h](608-resolution.md).

- At the beginning of the named step, only a matching card already
  in its owner's graveyard can trigger its own return. Its owner
  controls the ability. Check whose turn it is against that player.
- Test an intervening condition when the step begins and at resolution.
  This includes counts accumulated earlier in the turn, even before
  the card reached the graveyard.
- Put a qualifying ability on the stack before making a `may` decision.
  A mandatory return needs no choice. A paid return needs the ordinary
  resolution payment. Moving the card requires the original graveyard
  object even if it left the graveyard and came back.
- Scope the step watch to upkeep, beginning of combat and the end step.
  Require a printed ability returning just its own card without targeting.

Invented games in `tests/forge_graveyard_step.rs`.
