# D-1820 Nearest defender in a chosen direction

[Comprehensive Rules](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt) 608.2d and 611.2a put the choice on resolution and keep the resulting restriction until its creator's next turn even if the source has already left play. A left choice follows the next occupied seat, a right choice the previous one. The last choice for that object supersedes earlier directions from it. Independent sources can disagree.

Under CR 508.1b–c, restrict declarations to that opponent and planeswalkers that opponent currently controls. Even battles they protect remain ineligible. If multiple restrictions leave no common defender the creature cannot be declared as an attacker. In two-player games both directions identify the other player. Recompute after eliminations (CR 800.4). Creatures entering attacking under 508.4 bypass declaration checks. See [Commander Masters release notes](https://magic.wizards.com/en/news/feature/commander-masters-release-notes) for the multiple-source and entering-attacking rulings.

The compiler accepts only the direct temporary restriction with no extra filters or remembered objects. The tests cover save and restore during the choice, changed and expired restrictions, source removal, elimination, multiple activations and independent choices.
