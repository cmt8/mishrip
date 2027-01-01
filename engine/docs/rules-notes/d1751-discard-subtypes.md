# D-1751 — Match discarded cards by any of several subtypes

CR 205.3, 603.2c and 701.9. A discard of one card with several matching
subtypes is one occurrence. A batch of discards can qualify several times
for an ordinary per-card trigger. Subtype matches use the characteristics
of the discarded card including changeling (CR 702.73). Ownership of a
hand card identifies the discarding player even with a replacement.

CR 701.9c makes the characteristics of a card discarded into a hidden
zone without revealing it undefined. Skip the subtype test in exactly
that situation as with the existing type tests. A public exile instead
of the graveyard is still a discard.

Accept alternative subtype heads only when every head is known and every
alternative applies to the same discarding player. Keep the distinction
between per-player groups and per-card triggers.
