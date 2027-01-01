# D-1607 Shuffle one target per player and cast the first nonlands

See [CR 101.4, 115.7, 118.9, 400.7, 601.2c, 608.2b–h and
701.24](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
effective 2026-11-06, and [exile until a match](d1205-exile-for-cast.md).

- Each player still in the game must control a legal target when
  casting. A target that leaves or changes controllers before resolution
  is illegal for its original slot. Skip that slot, including the
  associated library search. If all targets are illegal the spell
  does not resolve.
- Move all legal targets together. Each affected owner shuffles once,
  even for tokens. The players who controlled those permanents each
  exile the top card of their library simultaneously, repeating for
  each unfinished library through the first nonland or exhaustion.
- Check actual cards in exile. Return the other cards to their
  owners’ library bottoms in independent random orders before the
  first cast. In APNAP order each affected player may cast their own
  nonland without paying its mana cost. Declined or uncastable cards
  stay exiled. Players receive no priority between these casts.

Tests in `crates/harness/tests/forge_shuffle_each_cast.rs`.
