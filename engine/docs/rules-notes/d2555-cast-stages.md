# D-2555. Resuming a cast

CR 601.2a–i defines the order of announcement, choices, price,
mana abilities, payments and completion. CR 602.2b and 603.3d
reuse parts of that procedure for abilities. Keep the same
transition graph for all three entry points.

A stage either hands the current cast back to the dispatcher or
returns a flow to the outer interpreter. Only the latter can ask
the host for input, resolve a replacement or run another frame.
A resumed stage consumes the existing answer at the same point
as before. A local transition cannot consume it a second time.
The cast stays in the box owned by the outer frame. This keeps a
pause from copying the whole cast into a new allocation.

For verification, compare the old and new dispatch patterns and
stage bodies after normalizing the control transfers, the path
from each submodule and the borrowed input. Keep the serialized
stages, trigger ordering, mana choices, and the points at which
the spell appears on the stack and becomes cast unchanged. Check
resumption with the existing interrupted payment, cast and trigger
tests, the golden games, and both seeded ranked-card replays.
