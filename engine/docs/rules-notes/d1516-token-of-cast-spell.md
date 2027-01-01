# D-1516. Create a token that copies the spell just cast

See [CR 707.2, 707.9, 707.10f](707-copies.md), [CR 601.2i](601-casting-602-activating-605-mana.md), CR 111.13 and CR 608.2h.

- A cast trigger can direct the controller to create a token immediately. Read the source spell's copiable values, even after a counterspell removed that spell. Apply the nonlegendary exception and use the usual token creation and entry processing.
- This instruction never places a spell copy on the stack. There is no second cast, and token creation replacements can apply. Ordinary cast triggers that copy a spell use D-1499 and D-1828.
- D-250. The pinned Osgood, Operation Double script specifies a spell copy. Its Oracle instruction instead creates a token directly. Correct the instruction only after checking both full fingerprints. Reject other versions pending review.
