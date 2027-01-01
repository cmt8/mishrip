# D-571 — Compare a target's mana value with its controller's graveyard

See [CR 115.1, 202.3e, 404.1, 601.2c, 608.2b](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [resolution](608-resolution.md).

* Count all cards in the graveyard of the targeted spell's controller
  or the targeted permanent's controller. Its owner can be different.
  Use the value of X chosen for a spell on the stack. On the battlefield
  X in a mana cost contributes zero.
* Check when determining legal modes, choosing targets, redirecting or
  copying, and at resolution. A change of controller or of graveyard
  size can make the target illegal. An uncounterable spell can still
  be targeted, as usual.

Forge SpellAbility checks TargetsWithControllerProperty on card and
stack candidates against the corresponding controller's graveyard.
