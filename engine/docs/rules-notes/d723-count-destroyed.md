# D-723 — Counting destruction when regeneration is prohibited

Read [destruction and its possible replacements](d544-destroyed-values.md),
[CR 701.19](701-regenerate.md) and
[remembered cards](608.2c-400.7j-those-cards.md).

* A destruction instruction prohibiting regeneration ignores
  regeneration shields. Indestructible, shield counters and umbra
  armor still apply.
* Count each object actually destroyed, including tokens. A change
  of destination to exile still counts. Do not count a permanent
  that stayed on the battlefield. Complete all move replacements
  before measuring this number.
* A following draw instruction performs that many separate draws.
  This remains one spell resolution without intervening priority.

Forge DestroyAllEffect can set both NoRegen and RememberDestroyed.
The latter remembers only successful destructions.
