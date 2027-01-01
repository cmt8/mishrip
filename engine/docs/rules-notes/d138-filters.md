# D-138 — Counting colors, alternative targets and properties of this object

Use the November 6, 2026 Comprehensive Rules and the extracts below.

- [CR 105.2a–c](d108-protection.md) distinguishes an object with one
  color, two or more colors and no color. Test the colors of the object
  being evaluated. A hybrid mana symbol can supply two colors. The
  player's method of paying for it cannot change them. Effects changing
  colors apply in [layer 5, CR 613.1e](613-layers.md). A condition or
  affected set in that layer can depend on another effect changing colors
  (613.8a).
- [CR 115.1–2 and 120.1](d105-player-or.md) permit one target chosen
  from a player category and a category of permanents. Under
  [CR 102.2–3](d115-for-each.md) opponents exclude the controller.
  In "target opponent or planeswalker" the qualifier opponent applies
  only to players. An otherwise legal planeswalker controlled by the
  player making the choice still qualifies. [CR 608.2b](d119-object-conditions.md)
  requires checking target legality on resolution.
- [CR 400.7](d100-this-turn.md) distinguishes an object that changed
  zones from its former self. A test about "this permanent" does not
  match another permanent with the same name. A static ability uses
  the current layer walk ([CR 611.3a and 613.1](613-layers.md)).
  A condition on an activated ability is checked as it is activated.
  For an instruction of a resolving ability that asks about a source
  no longer in the expected zone, [CR 608.2h](508-701-attack-triggers-keyword-actions.md)
  uses the source's last known information. An intervening if
  ([CR 603.4](603-triggered-abilities.md)) has to be checked twice.

Forge's [filter grammar, §4](../forge/script-format.md) combines
properties within each alternative by AND and alternatives by OR.

[CR 603.10a](603-triggered-abilities.md) looks back when a permanent
leaves, so a filter on what died uses the characteristics, counters and
combat role from before the event. [CR 608.2a, 608.2h](d119-object-conditions.md)
require an intervening if about the source to use its newest applicable
information. When the source leaves before resolution, use what was
known when it left. Restrict these checks to characteristics and counters
preserved in the source's last known information. See also
[CR 107.4e](d124-hybrid-mana.md) for hybrid symbols and
[CR 122.1](122-counters.md) for counter kinds.

[CR 111.12](707-copies.md) distinguishes making a token from an
absent object from copying one using its last known information.
A death trigger requiring a copy of the departed source cannot be
implemented by looking for a live permanent. The engine retains its
last characteristics, but lacks the full copiable values for that copy.
