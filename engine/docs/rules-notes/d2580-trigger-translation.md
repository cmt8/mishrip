# D-2580. Trigger recognition and instruction translation

Keep the priority of special script forms. Recognizing one stops
the search even when a malformed instruction records a blocker.
A generic trigger has a separate event, intervening condition,
activation and payment limits, instruction, and final assembly.

Read limits before compiling the action. A secondary line can extend
an earlier event without compiling another body. During instruction
translation the event supplies the player and object bindings.
Restore the outer bindings before wrapping optional instructions or
checking whether a second body matches an earlier one. Keep failed
translations distinct from valid absent conditions or deciders so
the compiler reports all the fields it could not read.

Let each stage return before the next starts. Only the bindings and
results cross those boundaries. In particular the large intermediate
values needed for recognition and assembly are absent when the
translator recurses into a granted ability. There is no change to
the card model, the rules for triggering, or the replay format.
