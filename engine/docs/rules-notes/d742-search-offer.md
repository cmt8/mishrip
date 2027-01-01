# D-742 — Search offers and their rewards

Comprehensive Rules effective November 6, 2026.
[CR 701.23](d382-library-search-triggers.md),
[CR 608.2c–d](608-resolution.md),
[CR 101.4](508.1-509.1-declarations.md),
[2013-10-17 rulings](https://mtg.wtf/card/c13/174/Tempt-with-Discovery),
[Forge ChangeZone](../forge/effects.md).

- Resolve the first search and entry before giving opponents the
  choice. Ask opponents in turn order starting after the spell's
  controller. Previous acceptances are public. Make all these
  decisions before looking in any opponent's library.
- All accepting opponents search. Their results move together.
  A search for a card with a stated quality may find nothing,
  even if a match exists. Count actual searches, including misses.
- Repeat the controller's search and entry once for each opponent
  who searched. A player who searched at least once shuffles
  only once, after the entire sequence.
- Each library view is private. Trigger detection follows the
  ordinary search instructions, with triggers waiting to go
  onto the stack until after the spell finishes resolving.

Invented games in the harness test forge_search_offer.rs.
