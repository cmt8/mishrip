# D-713 — Airbend

Read [CR 701.65](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[CR 118.9, 601.2](118.9-alternative-costs.md), [Avatar mechanics](https://magic.wizards.com/en/news/feature/avatar-the-last-airbender-mechanics)
and [the release notes](https://magic.wizards.com/en/news/feature/avatar-the-last-airbender-release-notes).

* Exile the legal objects together. Only cards actually exiled by
  the instruction receive permission. Tokens leave with the others
  but do not provide castable cards. No choice to cast is made here.
* While the resulting object remains in exile its owner can cast
  that card using an alternative cost of two generic mana. This
  does not permit a land play. Other costs, timing restrictions
  and targeting requirements continue to apply. A spell with X
  in its mana cost has X equal to zero on this payment route.
* The permission does not depend on the source staying in play.
  Another zone change, even a return to exile, produces a new
  object and ends this permission. An independent casting
  permission still operates on its own terms.

Forge AirbendEffect checks the resulting exile object before creating
its owner-specific permission. It uses MayPlayAltManaCost rather than
granting an ability to the printed card.
