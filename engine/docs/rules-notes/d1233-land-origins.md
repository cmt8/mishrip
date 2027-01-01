# D-1233 — Playing a land from outside your hand

Comprehensive Rules effective November 6, 2026.
See [CR 108.3, 116.2a, 305.1 and 603.2](d381-land-play-triggers.md),
[CR 601.2a,i](d175-cast-zones.md) and
[CR 400.3 and 407.1–2](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

- A land play has an origin independent of the playing player. A
  player's own hand can contain only their own cards. A play from
  a hand of a card another player owns therefore came from a different
  hand. Ownership is independent of control.
- In the supported game the origins outside hands are the library,
  graveyard, exile and command zone. The optional ante variant is
  absent. Never infer additional origins from a partial list.
- Match a play event only once, even when the same ability has
  several alternatives. Casting a spell has a separate origin check.
  Putting a land onto the battlefield and copying a spell on the
  stack are neither action.

Invented games in `tests/forge_land_origins.rs`.
