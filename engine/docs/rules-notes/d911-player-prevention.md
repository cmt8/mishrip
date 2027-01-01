# D-911 Trigger once on damage prevented to the controller

See [CR 603.2c, 603.2g](603-triggered-abilities.md),
[CR 615.5–7, 616.1](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [simultaneous prevention](d268-prevention-counters.md).

- Prevention is a distinct event. A damage-dealt ability sees
  only unprevented damage. A prevention trigger sees only
  amounts actually prevented. Redirection, damage reduction by
  other replacement effects, and life loss do not count.
- Forge's `DamagePreventedOnce` with `ValidTarget$ You` refers
  to the controller as the recipient. Combine simultaneous
  sources for that player. Separate damage events may trigger
  separately even during the same turn.
- Preserve totals during shield allocation and replacement
  ordering. The triggered ability goes on the stack before the
  next priority window, including after full prevention.
