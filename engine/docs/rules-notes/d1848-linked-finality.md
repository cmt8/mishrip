# D-1848 Casting owned creatures from linked exile with finality

CR 607.2a and 601.3. Link the objects actually exiled by one graveyard-targeting activation. The controller may cast spells from their own face-up cards in the group. Check the proposed spell's creature type and subtype, including when choosing faces. Ordinary timing and costs apply to every cast.

CR 601.2i, 400.7a and 614.12. Reuse the external finality replacement from D-1236 on the exact spell cast using this permission. Losing the source after casting leaves the replacement in force. A different casting route and a future cast of a countered card receive no benefit from the first cast.

Import the battlefield permission, static spell trigger, remembered-spell replacement, counter and cleanup together. Reject ambiguous exile sources and changed scopes or counter effects. `forge_linked_finality` checks repeated use, owner and source restrictions, payment, timing, flash, saved actions, independent casts and source departure.
