# D-984 — Use the actual number of counters removed

Read [counter removal](d150-remove-counters.md),
[CR 608](608-resolution.md), [CR 701.27](701.27-transform.md),
[mana combinations](d363-mana-combinations.md)
and [Forge RemoveCounter](../forge/effects.md).

- CR 122, 608.2c,h, 609.3 (2026-11-06). Resolve the removal through
  the ordinary event pipeline before counting its result. An empty
  or departed source contributes zero. A positive count can enable
  "if you do", and a higher threshold can depend on the whole result.
  Use counters removed by this instruction alone. Later instructions
  still read that result even if they change the source's counters.
- CR 608.2d, 701.27. "May remove those counters and transform" is
  one choice at resolution. It removes all counters of the stated kind
  when accepted. Keep the transform check on the same object.
- CR 106.3, 605.1b. A beginning-of-phase trigger that removes counters
  to add mana is a normal stack ability. Choose colors at resolution,
  one per counter actually removed if the script says "Combo Any".
- Forge RememberRemoved records one entry per counter. A single
  counter kind also allows a numeric RememberAmount. The cleanup
  closes this local result and does not expose it to later abilities.
