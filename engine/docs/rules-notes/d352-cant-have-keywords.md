# D-352 — Losing a keyword and being unable to gain it

[Comprehensive Rules effective 2026-11-06](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[abilities](113-abilities-given.md), [layers](613-layers.md) and
[variants of hexproof](d314-hexproof-from.md). Paraphrases follow.

* CR 113.10b–c, 113.11 and 613.1f. Apply an ordinary keyword loss
  once in timestamp and dependency order. An effect that says the object
  can't have the ability also stops later grants of it. Neither the
  loss nor the prohibition takes off a physical keyword counter.
* CR 702.11e. Losing hexproof removes every variant. A prohibition on
  hexproof also prevents later grants of any of those variants.
* CR 611.2c, 611.3a. Resolve a spell or ability that changes
  characteristics against a set of objects fixed at resolution.
  A static ability's set is live. When the prohibition ends, earlier
  and later grants still in effect apply again.

Forge's StaticAbilityContinuous.java and AnimateEffectBase.java call
addCantHaveKeyword with a set of keyword kinds and a timestamp. In the
pinned scripts the same kinds are removed and prohibited together.
The engine applies the paired operations in layer six.
