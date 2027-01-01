# D-1598 Waterbend a positive X for an activated ability

CR effective 2026-11-06. See [waterbend](d758-waterbend.md) and
[casting and activating](601-casting-602-activating-605-mana.md).

- CR 107.3a, 602.2b, 601.2b. The activator announces X. Enforce the
  printed minimum of one throughout, including activation previews.
- CR 701.67, 118.3, 601.2f–h. Each eligible artifact or creature can
  contribute once by tapping. That tap does not produce mana. A choice
  to tap for mana instead cannot also pay directly. Here waterbend is
  the whole activation price. The remaining generic requirement is the
  maximum amount payable this way.
- CR 611.2c, 613.4b–c. An effect setting creatures’ base power and
  toughness fixes X and its recipients on resolution. Counters and
  other later-layer modifiers still apply.

Require `Waterbend<X>`, `XMin$ 1` and `Count$xPaid` together for this
activation. Combined costs, trigger payments and spell additions still
require their own rules. Tests in `crates/harness/tests/forge_waterbend_x.rs`.
