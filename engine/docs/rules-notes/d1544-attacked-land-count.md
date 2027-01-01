# D-1544. Count lands of the player actually attacked

[CR 508.1b, 508.1m, 508.3a, 508.4, 603.2, 603.4 and 608.2h](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt). Extend [D-1250](d1250-attacking-library.md) with a direct defender.

* Check the actual attacked player at declaration, excluding a planeswalker or battle. This is part of the trigger event. A subsequent change of land count cannot remove or create the trigger.
* Only the controller looks. A chosen creature enters tapped and attacking that particular player. No choice of another player or planeswalker is offered. Keep the defending player's identity even if the original attacker disappears. Shuffle the remaining prefix to the bottom.
* The reviewed card has a public reveal flag despite private look wording in both inputs. D-250 pins the two sources. Only the top-card look flag changes.
