# D-397 — Share the listed abilities at resolution

[Comprehensive Rules effective 2026-11-06](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[608](608-resolution.md), [613](613-layers.md),
[702.11](d314-hexproof-from.md), [702.14](d353-landwalk.md)
and [702.16](d108-protection.md).

* CR 702.1c. An instruction saying the same is true for a set
  of keywords grants every applicable variant of each. If the
  only hexproof ability is hexproof from red, share just that
  variant instead of full hexproof. Retain each
  distinct kind of landwalk and each protection quality.
* CR 608.2h and 611.2c. Take one snapshot at resolution. Identify
  creatures the controller controls or creature cards in their
  graveyard as specified. Take the union of the listed abilities
  actually present before granting any. Freeze recipients then.
* CR 613.1f. The resulting grant is an ordinary temporary layer-six
  effect. Later changes to what another creature has do not change
  the snapshot. Prohibitions and later ability loss still apply.

Forge PumpAllEffect.java and PumpEffect.java filter keywords using
CardFactoryUtil.sharedKeywords and getSharedKeywords. Keep these
resolved effects distinct from static abilities that share keywords.
