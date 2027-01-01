# Count exiled cards by owner and exile through a card type

[CR 108.2–3, 400.7, 406.3, 603.2c, 604.3, 608.2b–c, 609.3, 613.4a, 613.4c, 614.6, 701.13a](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [the Umbris release notes](https://magic.wizards.com/en/news/feature/innistrad-crimson-vow-release-notes-2021-11-10).

- Count all actual exiled cards satisfying the owner relation to the
  ability's controller. Ownership remains available on face-down cards
  without reading their hidden characteristics. A card's own characteristic-
  defining ability sets power and toughness in all zones. An ordinary
  bonus modifies existing stats while the effect applies.
- One permanent qualifying through several alternatives makes one
  trigger. Resolve against the chosen opponent only if still legal.
  Exile the current top card, check what actually reached exile, then
  repeat through the first matching card. A replacement sending a
  matching card elsewhere does not satisfy the stop condition.
- Each exile is a separate zone change. An exhausted library ends
  the instruction. Exiling does not draw or cause a separate reveal.
