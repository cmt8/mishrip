# D-1073 Put triggers caused by another ability triggering on the stack second

See [CR 603.2–3, 603.7](603-triggered-abilities.md),
[CR 508.1, 508.4](d275-attack-history.md),
[CR 608.2c–d,h](608-resolution.md),
[CR 707.10 and 707.10c](707-copies.md)
and [activated ability copies](d599-copy-activation.md).

A creature's attack declaration or entry must be among the causes
of the specific triggered ability. The ability must belong to the
creature. Do not count a different source's ability, an ability
that failed to trigger or a creature put onto the battlefield
attacking. Check each actual trigger, including additional instances.
Capture the watching ability and its controller at this time.

Place ordinary triggered abilities on the stack in APNAP order,
including choices of modes and targets. Then place those caused
by another ability triggering in a second APNAP pass. Use an
occurrence identifier for each observed trigger, since one creature
can have multiple triggers and a single ability can trigger twice.
If the first ability could not be put on the stack legally, there
is nothing to copy. Independent instructions still happen.

Perform any counter placement before testing the threshold.
Read the current or last known counters of the original source.
A copy keeps the original decisions with the permitted opportunity
to change targets. If the original left the stack in response, use
its last known information. Making a copy does not trigger the
copied ability again.
