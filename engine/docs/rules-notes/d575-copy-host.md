# D-575 — Optional payment to copy an attached creature

See [CR 111, 118.3, 303.4m, 608.2, 614, 707.2](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [Modern Horizons 3 release notes](https://magic.wizards.com/en/news/feature/modern-horizons-3-release-notes)
on Springheart Nantuko.

* A condition inside the instructions is checked during resolution.
  It does not suppress the landfall trigger. Use the source's current
  or last known attachment. The attached object must be a creature
  controlled by the player resolving the ability for payment to be
  available. There is no target.
* Payment allows mana abilities. Copy that creature's copiable values,
  excluding counters, the Aura's bonus and other modifications.
* If no token was created this way, including if unable to pay or
  declining, create the fallback token. Both instructions use the
  normal token replacement and entry rules.

Forge CopyPermanent uses Defined Enchanted and an optional UnlessCost.
The Token subability describes the fallback on nonpayment. Oracle's
condition also checks the result of token creation.
