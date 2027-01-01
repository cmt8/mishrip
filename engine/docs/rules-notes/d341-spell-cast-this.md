# D-341 — A spell's own cast triggers

Comprehensive Rules, November 6, 2026. See
[announcing and casting spells](601-casting-602-activating-605-mana.md),
[trigger timing](603-triggered-abilities.md), [kicker](d178-kicker.md),
[cascade](d171-cascade.md), [spell copies](707-spell-copies.md)
and [resolution](608-resolution.md).

- CR 601.2i, 603.2–3. After casting is complete, a spell's own
  ability can trigger from the stack. Put it on the stack independently,
  selecting its own targets. The spell remains even if the ability
  has no legal target. If the same use of the word "target"
  requires two or more objects, there must be enough distinct
  candidates (CR 115.3, 603.3d).
- CR 113.7a, 608.2h. If someone counters the spell, its cast
  trigger can still resolve. A permanent arriving without a cast
  cannot produce this event. Copying a spell directly on the
  stack also does not cast it (CR 707.10). Effects that need
  a later permanent to retain a change made on the stack require
  separate handling across the zone change (CR 400.7).
- CR 107.3a, 601.2b, 601.2f–i. X is the number announced for
  the spell. Preserve that number on its own trigger independently
  of the actual payment or the object's later zone.
- CR 702.33a–e, 603.4. A linked kicker choice is fixed once the
  spell is cast. A cast trigger qualified by that choice can
  test it before choosing targets. Its truth cannot change when
  the spell leaves the stack.

See [Forge cast triggers](../forge/triggers-statics-replacements-keywords.md)
and invented games in `tests/forge_spell_cast_this.rs`.
