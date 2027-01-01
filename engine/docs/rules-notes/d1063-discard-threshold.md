# D-1063 Discard unless a graveyard count reaches a threshold

See [CR 608.2c, 608.2h](608-resolution.md) and
[D-529](d529-graveyard-conditions.md).

A draw followed by a conditional discard draws regardless of the
number of cards in the graveyard. Evaluate the condition when the
discard instruction is reached. For a nonnegative count, discarding
at six or fewer is the same as discarding unless there are at least
seven. This is a count test on the instruction, with no cost or
optional payment.

For the [single-card look in D-1062](d1062-toughness-above-power.md),
the same card goes into hand if it was not put onto the battlefield.
Use singular wording so the alternative destination is clear.
