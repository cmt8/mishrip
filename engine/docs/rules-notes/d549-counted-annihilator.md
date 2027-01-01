# D-549 — Annihilator based on counters

Rules effective November 6, 2026. See [annihilator](d547-annihilator.md),
[mana value](d204-spell-mana-value.md),
[entry replacements](614-616-replacement-prevention.md),
[resolution](608-resolution.md) and the
[June 7, 2024 ruling](https://mtg.wtf/card/mh3/15/Ulamog-the-Defiler).

* CR 614.12, 202.3, 406.3. For a permanent entering with counters
  according to the greatest mana value among cards in exile, use
  the cards already there. Inspect all owners' cards. X is zero
  there and face-down cards have no mana cost. When no card
  contributes, place no counters.
* CR 702.86, 608.2h. Grant an attack trigger even when the value
  of X is zero. The trigger counts the bearer's +1/+1 counters
  on resolution. If that object left, use its last known values.

Forge CardFactoryUtil gives the triggered sacrifice its own amount
expression. The static grant uses CardCounters on the bearer.
