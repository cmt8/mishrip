# D-257 — Follow a group of targeted permanents

[CR 115.3, 608.2b–c](d113-several-targets.md),
[resolution](608-resolution.md) and [Forge references](../forge/script-format.md).

- One occurrence of “target” can designate several different permanents.
  On resolution, check each chosen target. If every target is illegal
  the spell or ability does not resolve. Otherwise each instruction
  applies only to the legal targets it can affect.
- A later instruction about those permanents uses the same set. An
  untapped creature can still get the bonus after a request to untap it.
  A change in the stated targeting quality during the first instruction
  does not prompt another check. No additional target is announced.
- Complete each instruction before the next. Put counters on the group
  together, apply replacement effects, then count the resulting counters
  for a separate instruction to double them.
- Defined$ Targeted means the entire chain. Accept one bounded group
  of permanent targets with no move and no later additional targets.
  A division of damage or counters limits the first instruction, and
  does not divide a separate effect on each chosen permanent.
