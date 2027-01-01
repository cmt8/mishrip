# D-398 — Static changes to base power and toughness

[Comprehensive Rules effective November 6, 2026](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
See [base power and toughness](d119-base-pt.md),
[layer order](613-layers.md), [counts for each recipient](d392-affected-counts.md)
and [counters](122-counters.md).

* CR 611.3a and 613.4a–d. A static setter continuously sets
  either one base value or both, after characteristic-defining
  abilities. Leave the unspecified half alone. Modifiers and
  counters still apply, then any switching effects.
* CR 613.1d, 613.6 and 613.7. An animation affecting matching
  noncreature permanents starts in layer 4. Keep that set to
  apply the base values in layer 7b, even though those objects
  are now creatures. A later setter in the same sublayer can
  replace one or both values.
* CR 202.3, 122.1 and 608.2h. Use each affected permanent's
  own mana value or counters. A permanent with no mana cost
  normally has mana value zero. X off the stack counts as zero.
  A value of zero for toughness can cause the permanent to
  enter a graveyard during the next state-based check (704.5f).
* CR 107.1b and 109.5. Where both values are set to your life
  total, use the static ability's controller even when another
  player controls an equipped creature. A negative value used
  to set power or toughness remains negative.

Forge's StaticAbilityContinuous.java evaluates Affected amounts
for each recipient in the SETPT layer. It passes a missing half
to addNewPT unchanged. Ordinary X is evaluated for the source.
