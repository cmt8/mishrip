# D-857 Scale damage to a player and their permanents until your next turn

See [CR 603.2–3](603-triggered-abilities.md),
[CR 120.4, 614.5–6, 616.1](d121-damage.md),
[CR 611.2a–c](611.2-lasting-effects-615-prevention.md) and
[CR 500.4, 800.4m](d770-damaged-caster.md).

- A combat damage trigger records the player dealt damage. It
  creates a replacement effect only when it resolves. Damage that
  has already been dealt cannot be modified retroactively. An
  effect created in the first combat damage step can apply in the
  second step.
- The player is fixed. Whether a permanent qualifies depends on
  its controller when damage would be dealt. Include new entrants
  and control changes. A permanent that left and returned is
  checked anew.
- Each instance applies at most once to the same event. Multiple
  effects can apply in the order the affected player chooses.
  Use the modified amount for lifelink and damage history.
- The effect survives its source leaving. Its duration uses the
  controller of the resolving trigger, independent of the player
  who was dealt damage.
