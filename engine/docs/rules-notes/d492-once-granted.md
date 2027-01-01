# D-492. Separate once-per-turn triggers granted by permanents

[CR 101.2, 113.2c, 205.3, 400.7, 601.2i, 603.2c–d, 613.1f](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [D-112](d112-zone-change-triggers.md) count a trigger when it triggers.
The limit belongs to the particular instance. Two permanents giving
identical text to a creature give it two abilities. Each can trigger
once per turn, independently for each creature. Keep the donor object
in the ability identity. A changed zone creates a new object. Suppressing
a trigger for a second occurrence leaves the original trigger intact.

Test a cast that shares a creature type against the bearer as the spell
finishes being cast. A copy put directly on the stack is never cast.
Any counter kind qualifies when no kind is specified for an individual
placement. Apply a once-per-turn cap after detecting those placements.
A delayed or temporary grant needs its own effect identity and is
outside this change.
