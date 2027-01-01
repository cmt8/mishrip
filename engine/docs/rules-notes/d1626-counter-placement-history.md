# D-1626 Count counters placed on creatures and permanents this turn

See [counters](122-counters.md) and
[triggered abilities](603-triggered-abilities.md).

- CR 122.6 and 122.6a. Count actual placements, including counters
  a permanent enters with. Such a placement belongs to the player
  specified by the effect or, by default, the entering permanent's
  controller. Use the count after replacements.
- CR 603.10 and 608.2h. Record the permanent's types and controller
  at placement. Count a creature even if it later leaves play,
  loses counters or changes controllers. Distinguish counters you
  placed on an opposing creature from counters placed on your
  permanents by other players.
- CR 603.4. Update the entire simultaneous batch before checking
  conditions. Check intervening conditions both when triggering
  and on resolution. Earlier placements count even when the source
  was absent at the time. Reset all totals on each new turn.

Tests in `crates/harness/tests/forge_counter_placement_history.rs`.
