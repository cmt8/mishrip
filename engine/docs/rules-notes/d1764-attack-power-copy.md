# D-1764 — Compare a graveyard target to the attacking source’s power

CR 603.3d, 601.2c, 608.2b and 608.2h require a legal target both when
stacking this trigger and when resolving it. Compare mana value strictly to
the source's current signed power. If it departed, use the power it had on
the battlefield. This applies to a noncreature, nonland card in **any**
graveyard. A failed comparison leaves that card there.

CR 707.12 and 704.5e use the existing D-1651 sequence. Exile the card,
copy that specific new object and offer an immediate free cast of the copy.
The original remains in exile even if the player declines. Prowess
(CR 702.108) applies to the cast and includes the granting creature itself.
See the [Aftermath release notes](https://magic.wizards.com/en/news/feature/march-of-the-machine-the-aftermath-release-notes)
on Narset, Enlightened Exile.

The reviewed input lacked a spell restriction on the play instruction.
Forge's PlayEffect passes its ValidSA predicate to AbilityUtils, which
also tries the other face of a modal double-faced card, including a land.
The instruction only allows casting. D-250 pins both input and current
wording and supplies the missing spell restriction. Unreviewed play
instructions with no such restriction remain blocked here.
