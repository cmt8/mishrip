# D-2276 — Shuffle a permanent that died, then continue

Checked the [2026-11-06 rules](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
The [Core Set 2020 release notes](https://magic.wizards.com/en/news/feature/core-set-2020-release-notes-2019-06-25)
do not add a card-specific exception for Cavalier of Gales.

* CR 400.7e, 603.6c and 603.10a. The trigger knows the object that
  the dying permanent became in the graveyard. An omitted origin
  can be inferred for a self-death trigger that shuffles that card.
  Losing the card to a later zone change prevents moving it again.
* CR 701.24c, 701.24e and 400.3. Even if the specific card is no
  longer present or its movement is replaced, its owner still shuffles.
  The library can be empty. For a merged or melded permanent,
  track the resulting cards together and shuffle once per owner
  (CR 713.8c, 731.3c).
* CR 109.5, 608.2c and 701.22a. Scry after the shuffle. The ability's
  controller looks at their own library and makes the private choice,
  even if someone else owns the card.
