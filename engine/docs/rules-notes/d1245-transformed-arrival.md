# D-1245. Counting a transformed arrival and delaying a creature return

[CR 101.4, 107.3, 114.4, 306.5b, 400.7, 603.7c,
606.4, 608.2c, 614.6 and 712.11a–b](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
(effective November 6, 2026), [Magic Origins release notes](https://magic.wizards.com/en/news/feature/magic-origins-release-notes-2015-07-08).
See [the delayed return](d826-emblem-return.md) and
[choosing X](d1241-graveyard-x-return.md).

- Multiple creatures dying can trigger a permanent separately. The first
  resolution to exile it can return the new card transformed. Its other
  triggers still refer to the old permanent. If the source has already
  left or the exiled card cannot enter transformed, do not create the
  token conditional on that return.
- The return normally puts the card under its owner's control. The
  spell or ability's controller still creates the token. A planeswalker
  entering this way receives its starting loyalty.
- A loyalty activation choosing X requires both enough counters and
  a legal card at that mana value, including any additional conditions
  such as being nonlegendary. Each player discarding one card chooses
  privately in APNAP order before the discards occur together.
- An emblem can schedule the next end step return under its controller's
  control. Only the new card identified in the graveyard at the death
  can return, even if the same physical card later comes back there.

Invented examples in `tests/forge_transformed_arrival.rs`.
