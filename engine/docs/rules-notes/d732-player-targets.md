# D-732 — Optional target for each player while this source remains

Read [CR 115.3, 601.2c, 603.3d, 608.2b](d552-opponent-targets.md),
[CR 611.2b, 702.26f](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [the Lost Caverns of Ixalan rulings](https://magic.wizards.com/en/news/feature/the-lost-caverns-of-ixalan-release-notes)
for Kitesail Larcenist.

* Include the trigger controller among the seats to consider.
  For each seat they may choose one qualifying permanent that
  player controls. Exclude the source for an 'other' restriction.
  The ability does not target the players.
* Keep the chosen seat with each target. Recheck that seat's
  control on resolution, retaining the other legal targets. Skipped
  players do not supply replacement targets later.
* Make all changes to the eligible set as a single continuous
  effect, even if subsequent changes in control occur. A duration
  based on the source remaining on the battlefield does not require
  it to remain under the same controller or retain any ability.
* If that source is already gone, do nothing. End the effect on
  departure or phasing out of the source. Returning it later
  cannot restart the effect.

Forge uses the player count as the upper bound and explicitly
sets TargetsForEachPlayer. Animate uses AsLongAsInPlay for the
duration attached to that source.
