# One opponent's graveyard (D-163)

- [CR 115.3, 601.2c, 602.2b](601-casting-602-activating-605-mana.md).
  The cards selected for one group of targets must be distinct. When
  the text specifies a single opposing graveyard, all those cards must
  belong to the same opponent. Check that each possible first choice
  leaves enough other cards in that graveyard. Otherwise a player
  could start an activation or choose a mode they cannot complete.
- [115.7d–e](d082-top1000.md). Only the final target set matters.
  A player choosing new targets can move the whole group to a
  different graveyard. An already illegal target can stay unchanged.
  A legal one can't become illegal by keeping it while switching
  another card to a different graveyard.
- [608.2b](608-resolution.md). When one card is gone on resolution,
  the other targets can still be legal. A fixed minimum at announcement
  doesn't impose that same minimum on resolution.

[Forge target filters](../forge/script-format.md) specify individual
cards and counts. For multiple opposing graveyard cards, require
unambiguous singular or plural wording in the card's Oracle text.
See the four-player games in `crates/harness/tests/forge_one_graveyard.rs`.
