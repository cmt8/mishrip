# D-586 — Another cast with the same name this game

Comprehensive Rules effective November 6, 2026.
[CR 601.2a–i](601-casting-602-activating-605-mana.md),
[CR 400.7, 608.2c, 608.2n](608-resolution.md),
[CR 707.10, 707.12](707-copies.md)
and [2021 release notes](https://magic.wizards.com/en/news/feature/strixhaven-school-mages-and-commander-2021-edition-release-notes-2021-04-16).

- Record the public name of each spell at completion of casting,
  by the player who cast it. A countered spell counts. A copy put
  directly on the stack has no cast event. A face-down spell has
  no name and must never disclose the name of its underlying card.
- On resolution require that the resolving spell was cast from
  your hand and that you cast another spell with the specified
  name in this game. The earlier cast could have been from another
  zone. A later cast of the same physical card is a different spell.
  Do not count the resolving spell itself among the others.
- A win by instruction happens immediately. In the alternative,
  put the resolving spell beneath the specified number of cards
  in its owner's library, then gain life. Put it on the bottom
  if the library is too short. Do not look at or reorder the
  existing cards. The spell has already left the stack when the
  normal final movement to the graveyard would happen.

Invented games in `tests/forge_another_named_spell.rs`.
