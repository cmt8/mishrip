# D-932 Default library position on a hand destination

See [CR 101.4, 121.5, 401.4 and 701.20](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [D-753](d753-dig-battlefield.md).

- Forge's DigEffect uses −1 as its default library position.
  A card going to hand is unaffected by this value. The rest
  still goes to the destination and position specified for it.
- Looking at cards is private. If the instruction allows a player
  to reveal a card meeting a criterion, that player may decline
  even if there is a match. Ask even with no match, so other
  players cannot infer the contents from a skipped choice.
  Reveal only the chosen card.
- Preserve a random order instruction separately from an order
  chosen by the player. Moving a card into hand does not draw it.
- Some scripts omit the optional flag on a filtered one-card
  choice. Require agreement on the optional reveal in both the
  instruction and the card text before accepting that form.
