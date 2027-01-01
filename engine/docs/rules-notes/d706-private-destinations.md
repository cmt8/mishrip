# D-706 — Destinations after a private look

See [CR 400.2, 401, 701.20](400-hidden-information.md),
[CR 608.2c–d](608-resolution.md), [private looks](d331-private-looks.md),
[Core Set 2020 release notes](https://magic.wizards.com/en/news/feature/core-set-2020-release-notes-2019-06-25)
and [The Brothers' War release notes](https://magic.wizards.com/en/news/feature/the-brothers-war-release-notes).

* Look once at the specified top cards, limited by the size of
  the library. Only the decision maker sees the faces and the
  legal destinations. An observer must not learn whether any card
  qualifies by seeing a different kind of decision.
* A land put onto the battlefield tapped uses the ordinary entry
  procedure. This does not use a land play. Otherwise put a card
  in hand privately, without drawing. Randomize any remainder and
  put it on the bottom, leaving the rest of the library in order.
* A one-card look can instead allow a qualifying card to be
  revealed and put in hand. Even when it qualifies, the player can
  decline. In either case of declining or finding no match, the
  graveyard instruction is optional. A card left alone stays on
  top, without an order change or disclosure.

Forge PeekAndReveal remembers the privately inspected cards or the
revealed card. Each conditional ChangeZone is scoped to that look.
