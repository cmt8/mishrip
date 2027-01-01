# D-131 — alternatives within one trigger's object filter

The following rule extracts use the November 6, 2026 Comprehensive Rules.

- [CR 603.1, 603.2 and 603.2c](603-triggered-abilities.md) distinguish a
  trigger event from the properties of the object involved. When an artifact
  creature dies it satisfies both alternatives of "an artifact or creature",
  but there was one death, so that ability triggers once. If three such
  permanents die together a per-permanent ability triggers three times.
  [CR 603.10a](603-triggered-abilities.md) requires using each permanent's
  last known information and the source's ability before those deaths.
- [CR 205.2](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt) allows an object to have multiple types.
  [CR 400.7](d100-this-turn.md) gives an object in a new zone a new identity.
  "This permanent or another artifact" and "this permanent or an artifact"
  therefore have the same membership. An object that is the source qualifies
  directly. Any other object must match an alternative.
- [Forge's filter grammar, §4](../forge/script-format.md) tests a comma
  list with OR. The properties joined by plus signs apply to one alternative.
  A single selector can express several alternatives that differ only on
  one disjunctive property (e.g. creature types) if every other condition is
  the same. A choice of branches cannot be represented by combining all
  the independent properties into one selector.

Tests in `crates/harness/tests/forge_trigger_alternatives.rs`.

[CR 603.2d](603-triggered-abilities.md) also applies to an ability that
causes a trigger to fire an additional time. One qualifying source meeting
both branches causes one additional trigger. Keep different conditions in
different branches, including "other" when only one branch excludes the
source. [CR 603.7](603-delayed.md) distinguishes a delayed ability and
its own choices from the decision to create one. See also the timing of
Tiana's delayed ability in the [Dominaria release notes](https://magic.wizards.com/en/news/feature/dominaria-release-notes).

Under [CR 614.5](614-616-replacement-prevention.md), matching two source
properties does not permit replacing a damage event twice. Tapping under
[CR 701.26a](d087-tap-costs.md) likewise gives one event per object that
became tapped.

[CR 603.10a and 701.21a](603-triggered-abilities.md) require sacrifice
triggers to look back, including when the source itself is sacrificed.
The sacrifice of a creature with "this or another creature" thus triggers
its ability once. A death and a sacrifice are different events, even when
the same action produces both. A sacrifice remains a sacrifice if the
destination is replaced. Other player events in the same batch use the
current permanents. [CR 603.2d](603-triggered-abilities.md) permits extra
triggers limited to a source without requiring that it die.
