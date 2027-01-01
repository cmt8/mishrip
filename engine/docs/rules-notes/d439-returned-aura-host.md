# D-439 — Aura on a creature returned by a death trigger

Rules effective November 6, 2026. See [zone changes](608.2c-400.7j-those-cards.md)
and [creating Role tokens](d207-role-tokens.md).

* CR 603.6c, 400.7e, 113.7a. A creature with a granted death trigger
  identifies the card in the graveyard by the actual move. A card
  that has left the graveyard again cannot be retrieved through
  that trigger.
* CR 400.7j, 608.2c. The following instruction within the same
  ability can find the new permanent produced by that return.
* CR 303.4i, 111.8. Only create the Aura token if its
  intended host is present and legal. A token that died cannot
  return. No alternate host is chosen.

Forge TokenEffectBase.java resolves AttachedTo when creating tokens.
An adjacent return and Aura instruction naming the same triggering
card needs a local reference to the new battlefield object.
