# D-994 — First counter placement on a permanent each turn

Read [counter triggers](d153-counter-triggers.md),
[all kinds on one recipient](d717-every-counter-kind.md)
and [Forge trigger references](../forge/triggers-statics-replacements-keywords.md).

- CR 122.6, 603.2c, 603.10 (2026-11-06). A permanent entering
  with counters receives them as part of entry. Evaluate grants
  immediately after the event. Simultaneous counters of different
  kinds on one permanent satisfy “one or more” once.
- CR 603.2g. Only actual placements count. Prior placements of
  any kind on this object count even if those counters are gone or
  the triggered ability had not yet been granted.
- CR 400.7, 702.26d. A new object has its own first placement.
  A phased-out permanent keeps the original history. Reset the
  history on each new turn.
- Forge CounterTypeAddedAll with ValidObject Card.Self and
  FirstTime names the receiving permanent. A kind-specific
  CounterAddedOnce continues to ask about its own kind only.
