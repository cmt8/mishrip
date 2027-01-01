# Station (D-182)

- [702.184, 722 (November 6, 2026)](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
  A station symbol grants its abilities while the permanent has enough
  charge counters. If its striation includes a power and toughness box,
  the symbol makes the permanent a creature and sets its base power and
  toughness too. Other zones have no power or toughness from that box.
  The station activation itself works above and below the thresholds.
- [Station ruling in the Edge of Eternities release notes](https://magic.wizards.com/en/news/feature/edge-of-eternities-release-notes).
  Pay by tapping a different creature the activating player controls.
  The station ability checks the creature's power on resolution. Use
  last known information if the creature left the battlefield and put
  no counters if the power is negative. A copy of that ability still
  refers to the same tapped creature ([707.10](707-copies.md)).
- [602.2 and 602.5](601-casting-602-activating-605-mana.md).
  Use the normal sorcery timing check. The cost doesn't use a tap
  symbol, so even a creature that entered this turn can pay it
  ([302.6](d087-tap-costs.md)).
- [613.1d, 613.4b–c and 613.6](613-layers.md). A symbol that adds
  the creature type starts applying at layer four and still sets base
  power and toughness in layer seven. Apply bonuses and counters after
  setting base power and toughness.
- [Forge script format](../forge/triggers-statics-replacements-keywords.md).
  The threshold in the Station keyword agrees with the last station
  symbol for these scripts. Read the actual conditions from the
  continuous effects and check the correspondence when compiling.

Invented games in `crates/harness/tests/forge_station.rs`.
