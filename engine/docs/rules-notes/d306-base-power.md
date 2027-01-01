# D-306 — Power relative to base power and counters per creature

[Comprehensive Rules, November 6, 2026](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
See also [613 and 208.2](613-layers.md),
[608](608-resolution.md), [122](122-counters.md) and
[counter triggers](d153-counter-triggers.md).
Tests in `crates/harness/tests/forge_base_power.rs`.

- CR 208.4b, 613.4a–d. A creature's base power includes applicable
  characteristic-defining abilities and effects setting it to a
  specific value. Read that value after layer 7b. Compare against
  actual power after modifiers, counters and switching power and
  toughness. Damage assignment based on toughness changes neither.
- CR 107.1b, 608.2h. Compare signed values. A positive difference
  can exist even with a negative base. Evaluate each affected
  creature's amount independently at resolution, before placing
  any counters. An instruction to place a negative number of
  counters places none.
- CR 122.1a, 603.2c, 614.1, 616.1. Place counters as a single batch
  of independently replaceable events. Damage trigger tests use
  the source with its actual and base power when damage was dealt.
