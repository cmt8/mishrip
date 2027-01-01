# D-1025 — End a continuous type change when a tracked counter disappears

[CR 611.2a–c](611.2-lasting-effects-615-prevention.md) fixes the
recipient when an instruction resolves. A "for as long as" duration
begins only if the condition holds then. Putting a counter is a separate
instruction. Its success is neither necessary nor sufficient to start
the effect. Check what is actually on the target, including existing
counters if new counters were prohibited.

CR 122.1b makes a keyword counter grant its own ability in layer 6.
The type change from the resolving ability applies in layer 4 (CR
205.1b, 613.1d) in addition to the existing types. Moving the counter
cannot transfer the separate type change. Neither a change of control
nor the source leaving ends it. The last counter disappearing does,
even if immediately replaced by another instruction.

[CR 702.26f](d108-phasing.md) ends the duration if the tracked object
phases out, even though its counters remain. Leaving the battlefield
also ends it (CR 400.7). The same rule applies to a restriction that
lasts while its subject has a counter ([D-704](d704-vow.md)).
