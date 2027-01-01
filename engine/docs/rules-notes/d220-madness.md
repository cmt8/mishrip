# D-220 — Madness

Comprehensive Rules effective November 6, 2026.
[CR 702.35a–c and 400.7k](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[discard](d184-random-discard.md), [cycling](702.29-cycling-113.6-ability-zones.md),
[connive](d162-connive.md), [replacement ordering](614-616-replacement-prevention.md),
[trigger timing](603-triggered-abilities.md), [alternative costs](118.9-alternative-costs.md),
[cast during resolution](d103-play-permission.md) and
[Forge keywords](../forge/triggers-statics-replacements-keywords.md).
Tests in `crates/harness/tests/forge_madness.rs`.

- CR 702.35a, 701.9a–c. When the card would be discarded to its
  owner's graveyard, its mandatory replacement changes the destination
  to exile. The card is still discarded. For a competing replacement
  (614–616), the selected effect and the actual move both matter.
- CR 702.35a, 603.2–3. Exile this way triggers an ordinary ability
  of the card. Put it on the stack at the next priority check, after
  any ongoing payment or resolution finishes. Countering that ability
  leaves the card in exile.
- CR 702.35a–b, 601.2b,f–h. During resolution the owner may cast the
  same card for its madness cost. This uses a single alternative cost,
  independent of normal timing. Prohibitions, additional costs and
  normal target legality still apply. If not cast, put the card from
  exile into its owner's graveyard through normal replacement ordering.
- CR 702.35c, 400.7k. On that second move to a public zone,
  effects referring to the discarded card may still find it. A cast
  card is a different object. No ability is entitled to follow any
  subsequent move.
