# D-1183 Draw up to a chosen opponent’s hand size

See [choosing opponents](d374-opponent-resolves.md) and [CR 121.2, 402.3, 608.2c–d and 608.2h](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

- The player is chosen on resolution without targeting. Opponents with fewer cards are still eligible. Hand counts are public, and no player learns another player’s hand contents.
- The draw instruction compares the two hand sizes at that moment. Only a positive difference draws cards. Each draw can be replaced separately, without recomputing the count after each draw.
- Accept only a difference of the chosen hand minus yours, guarded by a comparison against one on the same expression. The choice expires at the end of this instruction.
