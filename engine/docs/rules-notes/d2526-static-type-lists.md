# D-2526 · Creature-type words in a static filter

[Comprehensive Rules, 2026-11-06](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
The relevant rules and constraints are as follows.

* CR 612.1–3. A text change affects a word in its correct role, including
  occurrences in a list of creature types. Card names, other words and
  abilities granted to the permanent in a later layer remain unaffected.
  A list with multiple matching entries is still one static ability.
* CR 613.1a, 613.1c, 613.6 and 707.2. Take the copiable values first,
  then apply text edits in order. The selectors of power and toughness
  bonuses use this resulting text. Copying a permanent does not copy
  its text-changing effects.
* CR 612.5. An exchange of rules text takes the text as it exists when
  exchanged. Edits to the type line stay with the original object.
  A subsequent edit may change the received ability. Applying the old
  type-line edits to that received ability again would be incorrect.
* CR 613.7. Sequential substitutions act on the previous result. When
  multiple words become the same type, match a qualifying permanent
  once. Preserve the original ability identity for dependency checks.

For a sufficiently long subtype list even a single possible destination
has more than 256 possible subsets. Keep one immutable definition and
apply just the ordered substitutions on the object. Retain the existing
construction limits for other text, including recursive token templates.
