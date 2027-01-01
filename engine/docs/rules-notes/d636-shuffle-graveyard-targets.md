# D-636. Shuffle any number of target cards from your graveyard

[CR 115.3, 608.2b, 701.24c–e](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
Choose distinct legal targets, including the option to choose zero.
When none were chosen the instruction still resolves and the player
shuffles, even with an empty library. The example in CR 701.24d
specifically covers selecting zero cards from a graveyard.

If every chosen target is now illegal, the spell or ability does not
resolve. Otherwise move all remaining legal cards together, then
shuffle the controller's library once. No order choice is required.
The count in the script must cover the entire set of eligible cards.
