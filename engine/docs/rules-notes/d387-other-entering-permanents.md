# D-387 — Other permanents in an intervening condition

Comprehensive Rules effective November 6, 2026.
[CR 603.2c, 603.4 and 603.6a](603-triggered-abilities.md),
[CR 608.2a–b](608-resolution.md),
[CR 400.7](d175-cast-zones.md) and
[Forge conditions](../forge/triggers-statics-replacements-keywords.md).

- After a batch enters, each qualifying permanent supplies a
  separate event. All the newcomers are on the battlefield when
  each event is checked. Count the controller's matching
  permanents except the permanent that supplied that event.
- Recheck before resolving the ability. If the entrant left or
  stopped matching, every remaining match can count. A permanent
  that left and returned is a new object. If a different match
  left, the original entrant is still excluded.
- Only treat a pair of Forge tests as one intervening condition
  when both filters agree with the entrant filter and the initial
  inclusive count exceeds the count of other permanents by one.
  Targets and any optional instructions keep their usual timing.

Invented games in `tests/forge_other_entering.rs`.
