# D-1542. Temporary basic land types

[CR 205.3i, 305.6–7, 514.2, 608.2c, 611.2c and 613.1d](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

* Select the lands the spell controller controls as this instruction resolves. Later lands are outside that set. Preserve each object's original subtypes, supertypes and abilities.
* Each basic land type confers its own mana ability. The change takes effect before the following instruction. It ends at cleanup.
* The exact Forge shape uses a remembered set, one additive continuous ability and default duration. Use the existing ApplyAll snapshot. Reject destructive type changes and other durations through the ordinary parameter checks.
