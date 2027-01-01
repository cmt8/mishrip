# D-963. Default position when choosing a card for exile

[CR 118.9a, 401.4, 406.3, 608.2d, 608.2g, 701.20](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
(effective 2026-11-06). See [D-932](d932-dig-hand-position.md)
and [DigEffect](../forge/effects.md#16-dig--928-cards-1008-lines--digeffect).

- The position parameter only controls placement within a library.
  Its explicit default −1 does not change an exile destination.
  Retain the separate bottom and random-order instructions for
  unchosen cards.
- Looking is private. The selected card becomes public in exile.
  The selection remains optional even if there is a legal card.
  Retain the private prompt when none match so skipping it cannot
  reveal information to another seat.
- When another instruction offers a free cast from among the
  newly exiled cards, the player may cast a legal spell during
  resolution. Other players get priority after resolution. Passing
  leaves the card in exile with no permission to cast it later.
