# D-2800. Counting a player's subtype after token creation

See [CR 107.3a, 601.2c, 608.2b,c,h, 611.2c and 614.6](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt) and the [Dark Salvation release notes](https://magic.wizards.com/en/news/feature/eldritch-moon-release-notes-2016-07-08).

- The spell requires a player and may have one separate creature target. Choosing zero for X and skipping the creature are independent decisions. Check the legality of each chosen target at resolution.
- Use announced X for the player's token instruction. If the creature is absent or illegal, that player still creates tokens. An illegal player supplies no information for the following instruction.
- Once token creation has finished, including replacements, count all permanents of the named subtype that player controls. Fix both negative modifiers at that point. A later change in the count has no effect.
- The controller of the spell need not be the player making the tokens or the creature's controller. Exercise different seats, token replacement, independent targets, X of zero, and saved state in `forge_token_then_shrink`.
