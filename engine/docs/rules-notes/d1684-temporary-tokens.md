# D-1684. Temporary token multipliers and the results of graveyard exile

Checked 2026-12-28 against the [2026-11-06 Comprehensive Rules](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt), CR 111.2, 113.7a, 400.7, 608.2c,h, 611.2a, 614.5, 614.16, 616.1 and 704.5i. [Forge's EffectEffect](https://github.com/Card-Forge/forge/blob/master/forge-game/src/main/java/forge/game/ability/effects/EffectEffect.java#L191-L197) installs a carried replacement in the command zone, overriding its printed active zone.

- A resolving ability may create a replacement effect through the end of the turn. It remains even if its source leaves. The controller of the effect determines whose tokens are modified. Apply each replacement only once to a given event, letting the affected player choose the order of competing replacements.
- Exiling all graveyards is one instruction. A later token count based on that exile uses cards actually moved to exile by that instruction. It excludes cards already exiled. Empty graveyards contribute zero.
- Spending the last loyalty counter can put the planeswalker into a graveyard before the ability resolves. That card can therefore be among the exiled cards.
