# D-395 — Change permanents controlled by a targeted player

[Comprehensive Rules, November 6, 2026](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
See [resolution](608-resolution.md), [layers](613-layers.md),
[creature types](d119-type-setting.md) and
[base power and toughness](d119-base-pt.md).

* CR 115.1, 115.10, 601.2c and 608.2b. Target only the indicated
  player. A legal player may have no qualifying permanents when
  targeted. A creature's shroud, hexproof or protection doesn't
  prevent the effect. If the player becomes illegal, apply no
  change to that player's permanents.
* CR 608.2h and 611.2c. Determine the affected permanents as
  this instruction resolves. Use each object's current controller
  and types, then keep this set fixed for the effect's duration.
  Changing controllers later doesn't remove a recipient and new
  arrivals don't qualify.
* CR 205.1a–b, 613.1d–g, 613.4b–c. Apply subtype, color, ability
  and base stat changes in their usual layers. Counters and
  modifiers still apply after a base value is set. An effect that
  expires at end of turn ends during cleanup (CR 514.2).

Forge's AnimateAllEffect.java and PumpAllEffect.java take the
target players' permanents before applying ValidCards. With
neither a target nor Defined, they start from the entire zone.
Keep rule changes that can apply to future permanents distinct
from the fixed set of recipients above.
