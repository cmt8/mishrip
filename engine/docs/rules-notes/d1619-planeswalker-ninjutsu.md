# D-1619 Planeswalkers with ninjutsu

See [ninjutsu](d245-ninjutsu.md) and [entering attacking](d107-enters-attacking.md).

- CR 702.49a–c and 509.1h. Ninjutsu checks the returned attacking
  creature when paying the cost. The source card in hand need not
  itself be a creature.
- CR 306.5b, 611.3c, 613.1d, 506.3 and 508.4. The planeswalker
  enters tapped with starting loyalty. Its own continuous effect
  may immediately make it a creature. Check the resulting permanent
  before placing it into combat against the previous defender. A
  noncreature can still enter but cannot be attacking.

Tests in `crates/harness/tests/forge_ninjutsu.rs`.
