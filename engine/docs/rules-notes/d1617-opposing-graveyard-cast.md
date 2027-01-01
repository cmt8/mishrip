# D-1617 Cast an opponent’s targeted graveyard spell with an exile replacement

See [CR 608.2b,g](608-resolution.md), [CR 702.99](d1301-cipher.md)
and [spell replacement](d867-graveyard-spell-replacement.md).

- CR 601.2c and 608.2b. Choose one qualifying card when announcing
  the original spell. Even if casting the card is optional, a target
  is required. An illegal sole target stops the entire resolution.
- CR 118.9, 608.2g and 601.2i. The controller may cast the card
  immediately without paying its mana cost. Check restrictions and
  additional costs normally. The original spell then finishes
  resolving before anyone gains priority.
- CR 400.7, 614.1 and 614.6. Only the resulting spell has its move
  to the graveyard replaced with exile. A counter also causes that
  replacement. Returning the spell to hand is unaffected. A later
  copy of the original spell chooses its own target.

Tests in `crates/harness/tests/forge_opposing_graveyard_cast.rs`.
