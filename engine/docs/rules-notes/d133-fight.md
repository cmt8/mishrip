# Fight and damage dealt by a target (D-133)

[Comprehensive Rules effective November 6, 2026, rule 701.14](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)

> 701.14c If a creature fights itself, it deals damage to itself equal to twice its power.

- **701.14a–b, 701.14d**. Each participant deals the other noncombat damage
  equal to its own power. If either one is missing from the battlefield, has
  ceased to be a creature, or was an illegal target, neither one fights and
  neither deals that damage.
- [115.3](d113-several-targets.md) distinguishes choosing two different creatures
  for one instance of “target” from choosing the same creature for two separate
  instances. Two independent slots can denote one object. In that case the single
  damage event of 701.14c matters for triggered abilities and prevention.
- [608.2b–d, 608.2f, 608.2h](608-resolution.md). Check target legality on starting
  resolution. Follow the instructions in order. A pump before the fight applies
  even if the other fighter is absent or illegal, and can change the amount of
  damage dealt. Check for two creatures on the battlefield at the fight itself.
  A previous incarnation can't fight from last known information.
- A target dealing damage on its own is a different instruction. It can use
  last known information under 608.2h, provided it was legal as resolution
  started. Its power and damage abilities belong to that object.
- Use [the ordinary simultaneous damage rules](d121-damage.md) for both
  directions of a fight in one batch. Combat-only prevention doesn't apply.

See [Forge effects §§7 and 46](../forge/effects.md) and the invented scripts in
`crates/harness/tests/forge_fight.rs`.
