# D-968. Choose one of the exiled cards to play through next turn

[CR 305.2b, 400.7j, 406.3, 508.1m, 603.2, 603.3c, 611.2a](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
(effective 2026-11-06), [Forge attack trigger](https://github.com/Card-Forge/forge/blob/master/forge-game/src/main/java/forge/game/trigger/TriggerAttacks.java#L55-L115)
and [D-103](d103-play-permission.md).

- A creature attacking and an opponent's spell newly targeting it
  are separate trigger events. The attack test uses the attacker.
  Only the targeting event tests the source of the spell. Announce
  one mode when putting the trigger on the stack.
- Exile the available cards face up. Choose exactly one among the
  cards actually exiled or none if all are missing. A single card
  leaves no choice. The others remain in exile without permission.
- The permission belongs to the resolving trigger's controller.
  It lasts until the end of that player's next turn or until the
  chosen card leaves exile, whichever comes first. Normal timing,
  costs and the limit on land plays still apply.
