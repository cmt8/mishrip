# D-688. Requiring a block against a particular attacker

[CR 400.7, 508.3, 509.1b–c, 611.2a, 611.2c, 514.2](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

* The attacker that triggered an ability can be a different object from
  the source of that ability. Keep those identities distinct when the
  effect requires a target creature to block that attacker if able.
* Both creatures must still be the same objects as the effect resolves.
  Changing zones breaks the relationship. Removing its source does not.
  Multiple copies of the requirement can apply independently.
* Count a requirement for that pair only on an otherwise legal block.
  Maximize requirements across the declaration. Do not force paying an
  optional cost or blocking an attacker the creature cannot block.
* Some requirements last this combat, others this turn. Preserve the
  latter during extra combats and clear them at cleanup.

* CR 601.2f, 702.6. An equip reduction from a Class level applies to
  the controller’s equip costs only while the Class has that ability.
