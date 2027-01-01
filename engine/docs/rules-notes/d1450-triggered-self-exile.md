# D-1450. A triggered ability exiles its source until the next end step

[CR 400.7j, 603.7a–c, 903.9a](d589-exile-return.md).
Each spell cast and each creature declared as an attacker can
trigger the ability. It goes on the stack normally. A creature
put onto the battlefield attacking was never declared.

Exile the specific source if it is still a permanent. Create
the delayed ability only for the new object reached by this
move. Another outstanding trigger for the old permanent cannot
exile it again. At the next end step return that same card under
its owner's control, even if another player controlled the trigger.

A commander moving to the command zone by a later state-based
action becomes a different object. The extra command-zone name
in a return filter cannot extend the lifetime of the exiled
identity or make that later object eligible.
