# D-347 — Card types of a discard

Comprehensive Rules, November 6, 2026.
[CR 603.2c, 603.10 and cycling](603-triggered-abilities.md),
[discard and replacement](d162-connive.md),
[madness](d220-madness.md), and
[Forge Discarded](../forge/triggers-statics-replacements-keywords.md)
§1.7.17.

- CR 701.9a, 603.2c. Count a discard for each card discarded by
  the selected player. A player discards from their own hand.
  Check every applicable trigger independently. A land creature
  can satisfy both land and creature triggers, but neither a
  nonland trigger nor a noncreature trigger.
- CR 603.10, 701.9c. Test the card after the event. Discarding
  into a hidden zone without revealing the card leaves its
  characteristics undefined. Even a negative type test cannot
  look at its hidden face. A reveal replacement makes those
  characteristics available.
- CR 702.29c–d, 702.35a. Cycling is also a discard and counts
  once, as does a discard redirected by madness to exile.
  An ability on the battlefield that excludes its own source
  cannot trigger for that source's own cycling from the hand.
- CR 400.7. Use the new object in its destination. An instruction
  looking for the discarded card requires its own reference and
  last known information rules.

Invented scripts in `tests/forge_discard_types.rs`.
