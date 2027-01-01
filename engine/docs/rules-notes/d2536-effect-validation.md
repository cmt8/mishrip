# D-2536 · Bound values in instruction validation

This is a compiler organization change. It adds no card syntax or game rule.

Retain one exhaustive match over the instruction vocabulary. Move the
shared reference and quantity checks into one immutable context, then
delegate large payload checks to the corresponding mechanic. Keep the
authored-parts and selector checks before the target reads and keep
the instruction-specific diagnostic last. Recurse with the same mode.
An X introduced by one instruction is available to later instructions,
and the result of an optional action is visible only to the correct
branch. Compare the ordered diagnostics and compiled definitions for
the same cached catalog on both sides of the change.
