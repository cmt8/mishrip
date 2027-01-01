# D-1182 Counting odd, even and maximum die results

[CR 107.3, 107.3m, 608.2c and 608.2h, 614.1, 706.1–6](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
See [rolling dice](d181-roll-dice.md).

- If an entering permanent's trigger uses its own announced X, use the amount supplied by the spell. A count of permanents instead checks the battlefield when the ability resolves. No dice means no roll event, replacements or roll triggers.
- Roll one batch through the replacement pipeline. Retain the controller's choices for ignored ties. A die that is ignored does not contribute to odd, even or maximum counts. The maximum face is determined by the number of sides, not the highest face among the results.
- Bind all three counts to the same kept dice. Execute following instructions in order, without intervening priority. A condition requiring an exact number of maximum results fails above and below the threshold. The supported Forge form has no modifier, result table, nested roll or chosen result.
