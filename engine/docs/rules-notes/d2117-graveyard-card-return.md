# D-2117 — Return individual cards arriving in a graveyard from anywhere

[CR 108.2, 114.2–4, 400.7, 603.5, 603.6, 603.6c, 603.10,
704.5i](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and the [May 1, 2012 rulings](https://mtg.wtf/card/j22/358/Tamiyo-the-Moon-Sage).

- A trigger watching a graveyard from anywhere observes each actual
  card in the destination. A token or a copy of a spell is not a card.
  A replaced move to exile gives no graveyard trigger. Use ownership
  even when a permanent had a different controller.
- Create both abilities on the same emblem as its creation resolves.
  A planeswalker reduced to zero loyalty goes to the graveyard first.
  A later trigger remembers that exact new object until resolution,
  with no target. The player may decline or take it into hand only
  while the identified card remains there, regardless of its origin.
  Leaving the graveyard and returning gives a new object.

Invented scenarios in `tests/forge_graveyard_card_return.rs`.
