# D-818 — Prohibit counters on a player

Read [player counters](d096-player-counters.md), [counter sources](d424-counter-sources.md)
and [rules about players](402-305-401.5-rules-about-players.md).

- CR 101.2 and 614.17 (2026-11-06). Check the player's current
  prohibitions before finding replacements. An impossible
  placement cannot trigger a counter ability. A restriction on
  one kind of counter leaves other kinds alone.
- CR 120.3b,g, 702.90 and 702.164. Damage still happens. Denying
  poison counters neither turns infect into life loss nor stops
  the ordinary life loss from toxic combat damage.
- CR 107.14, 122.1 and 701.34a. Keep existing counters. They can
  still be removed to pay costs. A player with counters can still
  be chosen to proliferate. Put only the permitted kinds on them.
- Forge CantPutCounter uses ValidPlayer for its player scope and
  optionally CounterType for the restricted kind.
