# D-1125 — State triggers for controlling enough matching permanents

CR 603.3, 603.4, 603.8, 608.2c and 701.21a. See
[D-1130](d1130-counter-threshold.md) and
[Forge state triggers](../forge/triggers-statics-replacements-keywords.md#14-state-triggers-mode-always).

* A positive control threshold on an Always trigger checks the
  layered battlefield, including tokens. It can become true while
  resolving another instruction. The ability waits for priority.
* Once triggered, suppress repeats until the original ability leaves
  the stack. Countering it permits another trigger if enough matching
  permanents remain. Losing some of them does not cancel a pending
  ability because the threshold is the trigger itself.
* A mandatory sacrifice acts on the same source object, provided
  that player still controls it. A spell whose mana value caused
  token creation need not resolve before the sacrifice.

Tests in `forge_control_threshold` cover entering with enough objects,
a casting trigger, simultaneous arrivals, losing the threshold,
countering the trigger and a change of control.
