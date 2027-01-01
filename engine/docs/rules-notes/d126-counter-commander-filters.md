# D-126 — counters and commander designation in object filters

The extracts linked here are from the November 6, 2026 Comprehensive Rules.

- [CR 122.1, 122.2](d105-counter-filters.md) define counters as markers.
  Any kind counts, including a keyword or stun counter. An object with
  no positive count has no counters. The new object after a zone change
  loses those counters by default. Under [CR 603.10a](603-triggered-abilities.md)
  and [608.2h](608.2h-its-controller-that-player.md), test a departing
  permanent using the counters on its last known object. Use the same
  counter list as the existing test for one kind.
- [CR 903.3, 903.3d–e and 903.9](903-commander.md) attach commander status
  to the individual card. The same designation follows the card to each
  zone and survives changes of controller. A commander spell is a spell
  represented by a designated card, including one cast from a hand. A
  permanent can be the commander's new object after resolving. The owner's
  later choice to move it to the command zone does not change what it was
  when it died.
- [CR 707.2](707-copies.md) excludes commander designation and counters
  from copiable values. A commander copying a different permanent retains
  its designation. A token copying a commander gains none. Two copies
  of the same printed card in different players' decks can disagree.
- [CR 601.2c](601-casting-602-activating-605-mana.md) and [608.2b](608-resolution.md) require checking a target
  again on resolution. Static effects track the set of matching permanents,
  including changes to counters and control. The same filters also constrain
  [mana spending](d110-mana-riders.md) during casting when a script says so.
- Forge's [CardProperty vocabulary](../forge/script-format.md) and the pinned
  `CardProperty.cardHasProperty` use `HasCounters` for the presence of any
  counters and `IsCommander` for the card's designation. A leading `!`
  reverses that one test. `YouOwn` and `YouCtrl` are independent tests.

Tests in `crates/harness/tests/forge_counter_commander_filters.rs`.

## Greatest mana value among your commanders

[CR 903.3e](903-commander.md) permits finding the designated cards in every
zone. Test ownership regardless of controller. Use the current face and
copiable mana cost under [CR 202.3, 202.3b and 202.3e](712-double-faced-cards.md),
including the chosen value of X on the stack. Exclude phased-out permanents
under [702.26b](d108-phasing.md). If there is no such card, take zero.
The player's maximum can be reflected in a public creature's power without
showing anyone the objects in a private zone. Only the usual public list of
designated cards is needed. This covers the exact Forge expression
`Count$ValidAll Card.IsCommander+YouOwn$GreatestCardManaCost`.
