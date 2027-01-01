# D-1680. Damage multipliers on a resolving effect

Checked 2026-12-28 against the [2026-11-06 Comprehensive Rules](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt), CR 306.5b, 510.2, 611.2a–c, 614.5, 616.1 and 903.8. [Forge's EffectEffect](https://github.com/Card-Forge/forge/blob/master/forge-game/src/main/java/forge/game/ability/effects/EffectEffect.java#L191-L197) assigns replacements carried by the effect to the command zone.

- A spell or ability resolving can create a damage replacement with a fixed duration and a specific source of damage. The remembered permanent must still be the same object. Opponents are relative to the replacement's controller.
- Apply each eligible replacement once to each damage event, including separate combat damage steps. A combat-only multiplier excludes damage from activated abilities. Multiple replacements still use the affected player's choice of order.
- A planeswalker's printed loyalty and a separate entry instruction each apply. A command-zone cast count includes the spell being cast and previous casts of either commander, even spells that were countered.
