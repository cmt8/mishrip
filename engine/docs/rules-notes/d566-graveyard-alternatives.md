# D-566 — Different card types and subtypes in one graveyard target

See [CR 115.1, 115.3, 205.3, 400.7](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[resolution](608-resolution.md) and [layer rules](613-layers.md).

* CR 115, 601.2c, 602.2b. A target word with several alternatives
  still names one object. A card matching multiple alternatives must
  appear only once.
* CR 109.2, 205.3. An alternative can require both a card type and
  a subtype. The subtype in one alternative does not qualify the
  other. The graveyard restriction applies to every branch.
* CR 400.7, 608.2b. Resolve using the original target if that object
  is still present and meets at least one complete alternative.

Forge TargetRestrictions splits ValidTgts at commas before testing
the candidate. The target count belongs to the group as a whole.
