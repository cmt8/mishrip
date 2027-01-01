# D-1622 Cascade on the first spell cast each turn

See [cascade grants](d767-cascade-grants.md) and
[the first qualifying cast](d510-first-treasure-cascade.md).

- CR 601.2i, 611.3 and 613.1f. Apply the grant at completion of
  casting, including on another player's turn. A cast from any zone
  counts. Prior spells count even when countered or when cast before
  the granting permanent entered the battlefield.
- CR 702.85 and 707.10. Cascade triggers while the spell is on the
  stack. Keep the first spell's identity through later responses.
  Copying a spell without casting it does not consume the first
  cast. A spell cast by cascade is a later cast in its own right.

Tests in `crates/harness/tests/forge_first_spell_cascade.rs`.
