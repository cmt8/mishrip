# D-1088 Triggering when a player proliferates

[CR 603.2c, 603.3, 608.2c, 614.6 and 701.34a](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
See [D-716](d716-proliferation-count.md) for replacing the count.

Proliferating is the action of the player performing the instruction.
The player chooses any number of eligible permanents and players,
including none, and adds a counter of each kind already there to each
chosen recipient. Even choosing nobody completes the action. A trigger
on the player proliferating does not depend on how many counters were
added, or which opponents got them.

Each repetition is a distinct event. Put the check after the resulting
counter placements have passed through replacements. Pending triggers
wait until the entire resolving spell or ability is finished. Only
battlefield listeners are accepted here. See `forge_proliferation_triggers`.
