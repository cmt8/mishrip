# D-1547. Exile any number, return at the next end step and prevent damage

[CR 400.7, 500.4, 603.7, 608.2b–c, 611.2a, 615, 800.4m](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt). Combine the existing variable target group, delayed return and prevention effects.

* Announce any number of distinct target creatures. If every announced target is illegal, the spell has no effect. Zero chosen targets is legal. With some still legal, exile only those that remain legal together.
* Bind the beginning of the next end step to the resulting exile objects. Return them simultaneously, tapped, under their owners' control. Do not retrieve a card that left exile.
* Prevent all preventable damage to the controller until that player's next turn begins. Exile the resolving spell independently. No lingering protection for creatures or other players.
