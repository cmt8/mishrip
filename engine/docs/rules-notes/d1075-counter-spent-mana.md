# D-1075 Delayed mana from the actual cost of a targeted spell

CR 2026-11-06, 118.8–9, 601.2f–h and 707.10. Actual mana spent
includes additional costs and reflects alternative costs and reductions.
A spell copy on the stack was not cast and supplies zero. The spell's
mana value under CR 202.3 doesn't answer this question.

CR 608.2b–d, 608.2h and 609.3. With its only target illegal, the counter
spell does nothing. With a legal target the next instruction still happens
even if the target couldn't be countered. Check the resolving spell's
controller for the requested permanent then, using the target spell's
last known characteristics if it has already left the stack.

CR 603.7a–c and 505.1a–b. Store the payment total on the delayed trigger.
It triggers once, at the beginning of that player's next main phase.
Keeping the permanent until then isn't required.

Require the complete Forge chain with `RememberForCounter`,
`RememberObjects$ RememberedLKI`, `TriggerRemembered$CastTotalManaSpent`
and local cleanup. Keep the existing `RememberCounteredCMC` route
independent. See `forge_counter_spent_mana`.
