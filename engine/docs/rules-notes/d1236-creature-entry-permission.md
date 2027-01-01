# D-1236 — A graveyard cast that changes the creature spell

[Comprehensive Rules 118.3, 122.1h, 400.7a, 601.2h–i, 602.2b,
611.2a,c, 614.12 and 701.9a](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
(effective November 6, 2026), [The Lost Caverns of Ixalan release
notes](https://magic.wizards.com/en/news/feature/the-lost-caverns-of-ixalan-release-notes)
and [whole-hand payments](d1122-discard-hand-payment.md).

- A tap activation that discards your hand discards all cards in
  your current hand as a cost. An empty hand is legal. Retain the
  existing payment and replacement handling for simultaneous discards.
- A separate activated ability gives its controller one creature
  spell from their graveyard this turn. Make the choice when
  proposing a spell, respecting its cost and timing. Each resolution
  supplies a distinct allowance, independent of later source changes.
  Casting a spell by another method does not consume this allowance.
- After paying for a qualifying spell, add the creature type before
  cast triggers are checked. The type applies to the spell and
  continues on the permanent it becomes. Track a separate entry
  replacement on the exact stack object to add one finality counter.
  A countered spell still spent the allowance. A cast using some
  other permission gets neither benefit.
- A finality counter replaces a battlefield-to-graveyard move with
  exile. Removing all finality counters removes that replacement.

Invented games in `tests/forge_creature_entry_permission.rs`.
