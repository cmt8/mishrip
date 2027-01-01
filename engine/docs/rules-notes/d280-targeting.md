# D-280 — Stack objects that target something

Rules effective 2026-11-06. See [CR 115.9a–c](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[cast triggers and targeting](d123-cast-targets.md),
[608.2b](608-resolution.md) and [countering abilities](d107-counter-ability.md).

* 115.9b. A requirement that a spell or ability “targets”
  something asks about the current targets in their current
  zones. One match suffices. Use the present characteristics
  and controller, whether or not that target is still legal
  for the original spell or ability.
* Ignore a player who has left and an object that has changed
  zones. An object with the same name or the same physical card
  back on the battlefield is a different object. Do not use
  last known information here.
* 115.9a,c. Counting target selections, or requiring that a
  spell targets only one particular thing, asks a different
  question. Keep those predicates separate.
* 601.2c, 602.2b, 608.2b. Test at the choice of target and again
  at resolution. The present spell or ability still cannot
  target itself. “You” refers to the controller of the effect
  checking the original targets.

[Forge targeting grammar](../forge/effects.md) uses
`TargetValidTargeting` separately from the filter on the
stack object. Require an explicit battlefield qualifier on
permanent alternatives. Treat a strict self-reference on an
activated permanent as that source alone.
