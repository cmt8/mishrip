# D-392 — Counting separately for each affected creature

Use the [Comprehensive Rules effective November 6, 2026](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and the earlier [static modifier](d120-static-pt.md), [property count](d135-counting.md)
and [shared creature type](d380-triggering-creature-types.md) notes.

* CR 109.5, 301.5f and 303.4m. An equipment or aura can have a
  different controller from the permanent it is attached to. The
  static ability's controller determines whose creatures to count.
  An instruction about the affected creature uses that recipient
  for comparisons, attached Equipment and counters.
* CR 611.3a and 613.4c. Calculate the modifier for every recipient
  continuously in layer 7c. Read the relevant name, types, colors
  and controller after earlier layers. Apply counters' own effects
  separately from the modifier that counts them (CR 122.1, 122.1a).
* CR 205.3m and 702.73a. Count each other creature at most once.
  Two shared types work the same as one. Only creature types count,
  so a typeless creature shares none with a changeling. For a
  same-name test, a nameless object has no name to match (CR 201.2a).
* CR 105.2, 107.4 and 202.2. Colors of the recipient and mana
  symbols of a color in its cost are different quantities. Count a
  hybrid symbol once when it includes the specified color. Colorless
  objects have zero colors.

Forge's StaticAbilityContinuous.java delegates AddPower and
AddToughness amounts containing Affected to AbilityUtils separately
for every affected card. See [static parameters](../forge/triggers-statics-replacements-keywords.md)
§2.2. Expressions evaluated on the source keep the D-120 semantics.
