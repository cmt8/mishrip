# D-996 — Triggers when a permanent becomes monstrous

Read [monstrosity](d995-monstrosity.md), [cycling X](d411-cycling-x.md)
and [CR 701.37, 603.2, 603.3d, 603.10, 608.2b, 707.2](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

- Trigger once, immediately after a permanent becomes monstrous.
  Counter placement, whether from monstrosity or otherwise, cannot
  substitute for this event. Repeated activations of an already
  monstrous permanent generate no further event.
- Keep the original value of X for any resulting ability. Announce
  up to X distinct legal targets as the trigger goes onto the stack.
  Recheck them separately on resolution. If X is zero there can be
  no targets. If the source leaves, X remains the same.
- A token created as a copy of the source copies neither the
  designation nor its counters and can become monstrous itself.
- Only bind Forge TriggerCount$Amount in the permanent's own
  BecomeMonstrous ability to the number from monstrosity.
