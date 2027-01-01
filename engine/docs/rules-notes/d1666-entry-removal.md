# D-1666. Remove counters as a permanent enters

Checked 2026-12-28 against the [2026-11-06 Comprehensive Rules](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt), CR 614.12a, 614.17, 616.1, 122.6, 122.8 and 701.24c. [Forge's counter removal implementation](https://github.com/Card-Forge/forge/blob/master/forge-game/src/main/java/forge/game/ability/effects/CountersRemoveEffect.java#L111-L129) confirms its optional choice is a subset with no extra limit.

- Before the permanent enters, its entering controller chooses any number of eligible battlefield permanents. This choice does not target them. A permanent with multiple eligible types occurs once.
- Remove all removable counters in one batch. A prohibited removal cannot contribute to the count. Use the number actually removed across all chosen objects and kinds, multiplied by the specified factor, for the proposed entry counters. Later replacement effects see the updated battlefield.
- If a death trigger puts the departed permanent's counters on a recipient, it uses the last battlefield counts of each kind. A following instruction to shuffle a specific card still shuffles the library if that card has left the graveyard. As usual, an entirely illegal set of targets prevents the trigger from resolving.
