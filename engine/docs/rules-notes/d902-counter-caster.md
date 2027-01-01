# D-902 Check who cast a spell when a permanent stops it being countered

See [CR 101.2, 601.2i, 611.3, 701.6a](d339-next-uncounterable.md),
[CR 202.3e](d190-mana-value-filters.md) and
[CR 707.10](707-spell-copies.md).

- A prohibition on countering spells you cast uses the caster. A
  change in who controls a spell does not change who cast it. A copy
  placed directly on the stack has no caster.
- Check current spell characteristics when applying the counter
  instruction. For a spell on the stack X contributes its announced
  value. Reductions change the total cost, not the mana value.
- The permanent must have its ability when a counter instruction
  tries to act. The spell can be targeted regardless. A counter
  attempt can succeed if the permanent has left by that time.

[CR 107.3a, 118.7a, 202.3e, 601.2b,f–h](d507-spell-reductions.md).
The announced X participates in any minimum or maximum mana value
tested by a spell cost reduction. Count each printed X. A reduction
that starts at a threshold can make a higher value payable after a
gap. Test the first value in each new interval when determining
whether the cast is available. During announcement, offer only
payable values, including any overlap with other constraints.
