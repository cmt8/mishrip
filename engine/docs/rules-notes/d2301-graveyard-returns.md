# D-2301. Returning groups from graveyards

[CR 108.3, 109.2a, 110.2a, 400.3, 400.7, 608.2h, 603.6a](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
See also [the graveyard arrival rule](d1882-library-arrivals.md).

* Check the cards currently in the specified graveyards on resolution.
  Read the turn and origin of the move that created each graveyard
  object. A former visit to this graveyard is irrelevant. An object
  milled this turn qualifies for arrival from anywhere and fails a
  battlefield origin restriction.
* Use the card's current types in that zone. A card that matches several
  types moves once. A creature that died while controlled by an opponent
  still went to its owner's graveyard.
* All matching cards change zone in one event. A return to hand goes to
  the owner's hand. A player returning their own cards puts them under
  their control. An instruction to put others' cards under the resolving
  controller's control overrides that default. Auras and replacement
  effects use the ordinary entry procedure.

Test untargeted hand and battlefield returns, multiple owners, tapped
entry, control, filter overlap and a nonqualifying arrival.

[Commander 2019 release notes, Gerrard, Weatherlight Hero](https://magic.wizards.com/en/news/feature/commander-2019-edition-release-notes-2019-08-09)
confirm that the return includes earlier losses before the source entered
play and still happens if the source cannot be exiled on resolution.
