# D-2621. Token count from the sacrificed creature’s subtype and toughness

[CR 107.1b, 122.1h, 601.2h, 602.2b, 608.2h, 611.2e, 701.21a, 707.10](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and the [Modern Horizons 3 release notes](https://magic.wizards.com/en/news/feature/modern-horizons-3-release-notes).

- Sacrifice happens during activation. Use the creature's characteristics
  immediately before it leaves the battlefield for both the subtype
  check and its toughness. Include counters and continuous effects.
  A return to the battlefield produces a new object. A copy of the
  ability uses the original payment information.
- A successful subtype check replaces the ordinary token count with
  the creature's toughness. A nonpositive result creates no tokens.
  Otherwise the instruction uses its literal fallback count.
- Each sacrifice in a token cost must be legal. A nontoken with the
  specified subtype cannot pay a token-only price.
- An instruction returning cards with an added subtype applies that
  change as they enter. Finality counters replace movement to the
  graveyard with exile. They do not affect movement to hand.
