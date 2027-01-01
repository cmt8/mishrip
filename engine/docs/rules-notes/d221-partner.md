# D-221 — Partner abilities

Comprehensive Rules effective November 6, 2026.
[CR 702.124a–n](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[Commander](903-commander.md), [search](701-search-scry-surveil-library.md),
[triggers](603-triggered-abilities.md) and
[Forge keywords](../forge/triggers-statics-replacements-keywords.md).
Tests in `crates/harness/tests/forge_partner.rs`.

> 903.3. Each deck has a legendary card designated as its commander. That card must be either (a) a creature card, (b) a Vehicle card, or (c) a Spacecraft card with one or more power/toughness boxes. […]

- CR 903.3a, 702.124a–g. Deck construction considers an explicit
  permission to be a commander. Partner abilities allow at most two
  commanders, both legendary. The combined color identity constrains the
  100 cards including both commanders. Both start in the command zone.
  Tax and combat damage use distinct card identities.
- CR 702.124f–i. Plain partner pairs with plain partner. Named groups
  need the same group. Having multiple pairing abilities lets the
  player pick a qualifying one, without combining different rules.
- CR 702.124j. Partner with needs reciprocal full names for pairing.
  Independently of designation, entering with this ability triggers.
  The target player may search their own library for a card with that
  name, reveal the card found, put it into their hand, then shuffle.
  Declining skips the search and shuffle. CR 701.23b permits finding
  nothing during an accepted search.
- CR 702.124k,m. Choose a Background pairs with a legendary Background
  enchantment, which cannot be designated alone. Doctor's companion
  pairs with a legendary creature whose only creature types are Time
  Lord and Doctor.
