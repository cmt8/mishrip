# D-559 — Power used when crewing a Vehicle

See [crew and tap costs](d087-tap-costs.md) and
[layers](613-layers.md), CR effective November 6, 2026.

* CR 118.3, 601.2h, 602.2b, 702.122. Use the current contributions
  of the selected other untapped creatures. The player may stop once
  their total suffices. A newly entered creature can help.
* CR 101.1, 113.6, 613.1f. A creature's own ability to contribute
  extra power or to use toughness applies while it has the ability.
  Use its layered characteristics and check that the object being
  crewed is a Vehicle. Its actual power, including for attacks,
  damage, station and other costs, is unchanged.

Forge StaticAbilityTapPowerValue tests both ValidCard and ValidSA.
A fixed numeric Value modifies the contribution, while Toughness
uses the other characteristic.
