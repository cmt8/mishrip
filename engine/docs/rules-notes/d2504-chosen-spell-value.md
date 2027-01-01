# D-2504. Prohibit a noncreature spell with the chosen mana value

[CR 107.1, 107.3b, 202.3e, 601.2b, 601.2e, 601.3a, 601.3e, 607.2d, 614.12](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

* The incoming permanent's controller chooses a nonnegative integer during entry, without priority in between. Retain that choice on this object. A copy entering makes its own choice, and a new object does not inherit the previous choice.
* Each restriction applies to the proposed noncreature spell face. Each occurrence of X in its mana cost contributes the announced number. A prohibited value may leave a gap between two legal values. Intersect all such gaps with the affordable values and other restrictions. A free cast with a mana-cost X requires zero to remain legal.
* Use the engine's public number prompt for the full unsigned 32-bit range, without materializing all values. Retain the existing small menus on cards with printed bounds.
