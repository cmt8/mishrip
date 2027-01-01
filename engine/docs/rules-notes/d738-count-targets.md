# D-738 — Count permanents of chosen opponents

[CR 115.3, 601.2c and 608.2b,h](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[strive](d736-strive.md) and
[the rules for token creation](d113-created-tokens.md).

Choose any number of opponents while casting. The players are the
targets. A player with no matching permanents can still be chosen.
On resolution, only opponents still legal contribute to the count.
Check current card types and control then, including tokens.

Forge's TokenEffect uses the specified TokenOwner. A count of Valid
permanents with TargetedPlayerCtrl uses the opponents as the set of
controllers to inspect. The caster makes the combined number of
tokens as one instruction. The quantity is zero with no targets.
