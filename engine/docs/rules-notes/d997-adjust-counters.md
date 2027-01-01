# D-997 — Add or remove an existing counter, including on a suspended card

Read [suspend](d210-suspend.md), [choosing counters](d990-existing-counter.md),
[permanent prohibitions](d819-permanent-counter-prohibitions.md) and
[CR 122, 608.2b,d, 702.62a–b, 614.17](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

- A permanent with no counters is a legal target. In exile the card
  must currently have suspend and a time counter. Check again at
  resolution. A card with suspend and no time counters doesn't qualify.
- Select an existing kind on resolution, then choose whether to
  remove one or put one more on the object. Where the effect says
  “for each kind”, choose independently for the original set of
  kinds and apply the changes as one instruction. If no counters
  exist, do nothing. A prohibition against placing that kind leaves
  only removal available.
- A suspended card isn't a permanent. Effects modifying placement
  on permanents and abilities watching placements on permanents
  don't apply. Removal of the last time counter triggers the
  ordinary suspend play ability for that card's owner.
- Use the AddOrRemoveCounter API for one of the existing counters
  or one of each kind. Leave named kinds and conditional adjustments
  with different rules blocked.
