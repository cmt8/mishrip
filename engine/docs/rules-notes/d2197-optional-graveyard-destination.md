# D-2197 — Optional graveyard destination by mana value

Read the [Comprehensive Rules, 2026-11-06](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and the [March of the Machine: The Aftermath release notes](https://magic.wizards.com/en/news/feature/march-of-the-machine-the-aftermath-release-notes)
on Cosmic Rebirth. See also [D-661](d661-optional-graveyard-destination.md) and
[D-722](d722-graveyard-threshold.md).

* CR 110.4a, 115.1a, 601.2c. Choose one permanent card in the caster's
  graveyard, including lands. The mana value test applies to a later
  destination choice. A card over the threshold is a legal target.
* CR 608.2b–d, 608.2h, 202.3e. If the card is gone or otherwise illegal,
  no instructions happen, including life gain. Otherwise compare its
  mana value in the graveyard, counting X as zero. Within the threshold
  the caster chooses hand or battlefield, above it only hand applies.
  Resolve the life gain after that instruction in either case.
* CR 303.4f–g, 608.2d, 614.17. An Aura needs a legal attachment, and
  entry prohibitions limit the available choices. Such cards still
  qualify for the hand. Use the usual entry procedure after choosing
  the battlefield. Replacement effects on a legal move do not cause a
  second attempt using the other destination.

Require the entire Forge chain to link the same target, the remembered
change check, the unconditional life gain and the final cleanup. Use
one destination choice so the later instructions have no shared scratch
state and no second move of a card that already changed zones.
