# D-992 — Power and toughness counters with different values

Read [CR 122](122-counters.md), [layers](613-layers.md),
[counters in other zones](d277-layer-counters.md) and
[state-based actions](704-sba.md).

- CR 122.1a, 613.4c. Apply each signed component to the matching
  characteristic after setting effects and before any switch.
  A counter can change just one stat. Preserve its kind for
  proliferation, copying counters and last known information.
- CR 122.1, 122.3, 704.5q. Only +1/+1 and -1/-1 counters cancel
  in pairs during state-based actions. A +2/+2 counter remains
  a single counter even with two -1/-1 counters present.
- CR 122.2, 707.2. The original object retains its counters
  across copy effects. A new copy does not inherit them. A
  creature card can have counters away from the battlefield.
- Forge encodes a sign before each magnitude. Accept canonical
  pairs of the same sign. Distinguish -0/-1 from -1/-1.
- CR 602.5 and 608.2d. Reject a conflicting turn restriction
  on an any-upkeep activation. Two activations differing only
  by the counter kind cannot stand for a single choice on
  resolution. Both checks reject inconsistent scripts.
- CR 608.2c,h. Rechecking the source after placement can observe
  different values. Reject chains repeating the same source
  condition across a placement until their timing is proved.
