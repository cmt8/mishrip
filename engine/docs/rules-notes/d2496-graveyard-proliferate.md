# D-2496. Returning a card when its owner proliferates

See the [Comprehensive Rules, 2026-11-06](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt), the [proliferate release notes](https://magic.wizards.com/en/news/feature/phyrexia-all-will-be-one-release-notes) and [D-2252](d2252-graveyard-temptation.md).

- CR 108.4a, 113.6m. A card's ability to move itself out of its owner's graveyard works there. The owner is the player who must proliferate and who controls the trigger.
- CR 603.2c, 701.34a. The event is one completed proliferation, including a choice of zero players and permanents. Multiple proliferations create separate triggers.
- CR 400.7. Keep the graveyard object's identity on the stack. If the card changes zones, a pending return cannot move a newer object, even if it has returned to the same graveyard.
- `forge_graveyard_proliferate` covers owner and zone restrictions, two proliferations, responses and persistence.
