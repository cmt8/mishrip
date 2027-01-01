# D-679. One nonland or one group of nonlands milled

[CR 603.2c, 603.2h, 603.3d, 608.2h, 701.17](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and the [Fallout release notes](https://magic.wizards.com/en/news/feature/magic-the-gathering-fallout-release-notes).

* A mill instruction identifies the top cards after the number has
  been modified. Only the actual zone changes from those cards count.
  A move from the library to the graveyard for a different reason
  does not become a mill. A public replacement destination still
  supplies a milled card.
* A trigger for each matching card and a trigger for one or more
  cards are different. The latter combines simultaneous mills across
  players, even when owners order their graveyards separately.
* The event count determines the optional target limit on stacking
  and the token amount on resolution. It is unaffected by later moves.
  A limit on taking an optional action differs from a trigger limit.
* A dying source can supply its own power from last known information.
  AbilityUtils accepts this number as a direct expression.
