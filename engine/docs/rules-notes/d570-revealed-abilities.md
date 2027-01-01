# D-570 — Activated abilities of a revealed top card

See [CR 401.5–6](402-305-401.5-rules-about-players.md),
[activated ability grants](d422-gain-activated.md),
[linked abilities](d567-exiled-abilities.md), and
[the June 2020 rulings](https://mtg.wtf/card/m21/139/Conspicuous-Snoop).

* In layer six a permanent may acquire activated abilities from a
  matching revealed top card of its controller's library. Test the
  card as it exists there, including relevant cross-zone effects.
  Keep costs and activation restrictions. References to the donor
  by its own name refer to the permanent using the ability.
* CR 401.5, 601.2a, 601.2g–i, 602.2. If the top changes during a
  cast or activation the new card stays hidden until it finishes.
  It supplies no abilities during payment. The old top card on the
  stack has already stopped supplying abilities. Mana floated before
  announcing the spell can still pay its cost.
* CR 113.7a. Changing the top card after activation does not remove
  an ability already on the stack.

Forge StaticAbilityContinuous reads the cards in GainsAbilitiesOfZones
and applies the GainsAbilitiesOf filter. Require an unconditional
public reveal of the same top card and corresponding card filters.
