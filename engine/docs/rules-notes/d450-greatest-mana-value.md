# D-450 — Controlling a permanent tied for highest mana value

Comprehensive Rules effective November 6, 2026.
[CR 202.3](d190-mana-value-filters.md),
[CR 603.4](603-triggered-abilities.md),
[CR 608.2a and 608.2h](608-resolution.md),
[CR 613](613-layers.md) and
[related greatest-power comparison](d305-greatest-power.md).

- A check that you control a permanent of the given type with
  the highest mana value considers every permanent of that type
  on the battlefield. A tie with any player's permanent qualifies.
  If no matching permanent exists, no player satisfies the test.
- Read the effective type, controller and mana value. A permanent
  with no mana cost can tie at zero. X in the mana cost counts as
  zero away from the stack. A copy takes its copiable values.
- This is an intervening condition. Check at the beginning of
  the step and again before resolving. Use the current group
  each time, with the same trigger controller. The same
  permanent need not be highest at both checks.

Invented games in `tests/forge_greatest_mana_value.rs`.
