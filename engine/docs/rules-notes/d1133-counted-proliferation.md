# D-1133 Repeated proliferation from X or a permanent count

[CR 608.2c, 608.2h](608-resolution.md),
[CR 701.34a](d101-rule-counters.md),
[replacement effects](d716-proliferation-count.md),
[triggers after proliferation](d1088-proliferation-triggers.md),
[Forge Proliferate](../forge/effects.md).

- X paid to cast a spell is known on the stack. A count of creatures
  on the battlefield is read at the start of the instruction. Creatures
  that have left are excluded even if they entered earlier this turn.
- A count of zero makes no choice and causes no proliferation trigger.
  For a positive number make independent choices. Finish applying
  the resulting counters and checking triggers before the next
  proliferation. Choosing nothing still counts as proliferating.
- The count fixed by this instruction and any extra proliferations
  supplied by a replacement are independent. A change in the number
  of permanents satisfying the initial filter cannot revise the count.

Invented games in `tests/forge_counted_proliferation.rs`.
