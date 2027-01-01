# D-2317. Private resolver modules

The refactor follows [CR 608.2a–h](608-resolution.md) and the existing
[search and library rules](701-search-scry-surveil-library.md). It changes
no game rules, card data or replay format.

The resolver keeps one ordered work list. The frame holds all information
needed to resume it, including targets, pending choices and last known
information. Each proposed batch goes through the same replacement process
(CR 614–616) before later instructions can observe its result. The order
of choices and simultaneous actions under CR 101.4 and 608.2e–f remains
the responsibility of the instruction that requested the choices.

Mechanic modules can consult private resolution state. The visibility
module projects only the choices and revealed information that the
original frame exposed. No new field becomes visible through a client
view. Work discriminants, state field order and serialization attributes
must remain stable even when the methods using them move.

## D-2318. Dispatching individual effects

Effect evaluation still binds chosen characteristics before reading an
instruction and applies the same substitutions to that instruction.
The dispatcher chooses a typed operation, which can queue further work,
execute an existing direct action or return a batch of proposals. These
three paths remain distinct under CR 608.2c–d. Arguments passed to a
handler describe one instruction and never become part of a saved game.

## D-2319. Returning to the frame driver

A pending question pauses the same resolution at the same instruction.
An application, payment or other child frame runs above the resolver,
with the final frame pushed still next to run. A completed or abandoned
resolution returns its original flow directly. CR 608.2c–g and 616.1
continue to govern the timing of these questions and child actions.
The temporary control result exists only during a call to the engine.

## D-2320. Resuming individual instructions

Helpers share one input slot and consume it only where the original
instruction did. Completing a handler returns to the next work item.
A question or queued frame exits the loop immediately. Target information
is refreshed once per popped item before dispatch, including after
replacement actions resume the work list (CR 608.2b–h).

## D-2321. Resolution on a small thread stack

Under CR 117.4 and 608.2, the final pass resolves the top spell. A sweep
that destroys all creatures (CR 701.8) leaves the other permanents alone.
The regression starts a prepared four-player position and checks casting,
all four passes, the empty stack and the resulting zones on a thread with
a requested 2 MiB stack. Compiling the synthetic cards and building the
position run separately so this test measures engine work during play.

## D-2322. Preparing and completing group choices

A fresh card or player choice starts at the first player with an empty
record. A resumed choice keeps its original record and cursor. The last
player's answer must be gathered before the group result is applied
(CR 101.4, 608.2e–f). Reveal and search information, replacement checks,
moves and shuffles retain their order. Checking a new move batch starts
with its first potential Aura host choice (CR 303.4f–g).
