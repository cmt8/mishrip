# D-741 — Simultaneous mill and one choice from each graveyard

Comprehensive Rules effective November 6, 2026.
[CR 404.3, 701.17](d473-counter-and-cast.md),
[CR 608.2, 110.2a](d617-return-control.md),
[March of the Machine release notes](https://magic.wizards.com/en/news/feature/march-of-the-machine-release-notes),
[Forge RepeatEach, ChooseCard and AnimateAll](../forge/effects.md).

- Mill all players together, as many cards as each library has
  up to the stated number. Each player orders the cards that
  actually reached their own graveyard together.
- The spell's controller chooses a matching card from each
  graveyard, including older cards. This choice does not target.
  Skip a graveyard with no match. Bring all selected cards onto
  the battlefield at once under the controller's control.
- The next instruction affects the creatures that player controls
  at that time, even if they were present before resolution.
  Add the subtype without replacing their other types. A new
  creature entering later gets no such effect. A card leaving
  and entering again is another object.

Invented games in the harness test forge_graveyard_choices.rs.
