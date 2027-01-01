# D-380 — Other creatures and types shared with a triggering creature

Comprehensive Rules, November 6, 2026. See
[CR 205.3m](205.3-subtypes.md),
[CR 508.1m, 508.4](d128-attackers.md),
[CR 603.2c, 603.6a](603-triggered-abilities.md),
[CR 608.2h](608-resolution.md), and
[Forge's filter vocabulary](../forge/script-format.md) §4.

- Each creature declared attacking generates its own attack event.
  The triggering attacker means that creature, independent of the
  source of the ability. Entering attacking does not generate an
  attack event but the creature is attacking.
- Count the qualifying battlefield creatures at resolution. Apply
  “other” relative to the triggering creature, by object identity.
  Include the triggering creature in an unrestricted count when
  it meets all tests. Count each permanent once, even if it shares
  several creature types.
- CR 205.3m, 702.73a. Only creature types qualify. Changeling
  shares a type with every creature that has a creature type,
  including another changeling. Two typeless creatures share none.
  Current characteristics, including type changes in layer 4,
  determine the comparison.
- For a triggering creature that left the battlefield, use its
  last known characteristics. A bonus to that object cannot
  transfer to its successor. A resolving power bonus is fixed
  when the continuous effect begins (CR 611.2c).

Invented games in `tests/forge_triggering_creature_types.rs`.
