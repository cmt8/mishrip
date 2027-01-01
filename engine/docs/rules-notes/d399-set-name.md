# D-399 — Setting an enchanted creature's name

[Comprehensive Rules effective November 6, 2026](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
See [layers](613-layers.md), [type changes](d119-type-setting.md),
[names](d135-counting.md), [copy effects](707-copies.md) and
[state-based actions](704-sba.md).

* CR 612.8 and 613.1c. A continuous effect setting a name
  replaces the object's previous names with the supplied one
  in layer 3. Apply a later name setter over an earlier one.
  Copy effects in layer 1 do not copy the name an Aura gives
  a creature in layer 3 (CR 707.2).
* CR 613.1d–g, 613.4b–c and 613.6. Apply each other part of
  the Aura's change in the corresponding layer on the same
  recipient. Setting its colors replaces all its prior colors.
  Replacing creature types or card types doesn't by itself
  remove a supertype.
* CR 201.2a, 611.3a and 704.5j. Use the current name for the
  legend rule. End the effect as soon as the Aura leaves or
  ceases to be attached to that permanent.

Forge's StaticAbilityContinuous.java applies SetName as a text
change and treats ChosenName as a distinct reference to the host
card's choice. The latter needs a separate choice mechanism.
