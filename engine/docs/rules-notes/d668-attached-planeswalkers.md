# D-668. Attached planeswalkers

[CR 301.5, 306, 508.1b–d, 508.4, 510.2, 510.4, 603.2,
605.1a, 606 and 608.2](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
[Aetherdrift release notes](https://magic.wizards.com/en/news/feature/aetherdrift-release-notes).

Check the attachment restriction on the attacked permanent during the
declaration. Attaching a planeswalker later does not remove it from
combat. It can still lose loyalty to damage. A loyalty ability is not
a mana ability, even if its effect can add mana.

A trigger an Equipment grants to itself refers to its own host. Test
the attachment and the active player when the host deals damage. Group
actual combat damage by source within a damage event, even if split
among recipients. A second damage step is a separate event. Detaching or
moving the Equipment after triggering does not undo the trigger or move
the reward onto a new object.
