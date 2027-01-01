# D-1847 Paying or targeting a linked exiled creature card

CR 400.7, 607.2a, 713.8c and 731.3c. A death yields one trigger. Its objects include the still-present graveyard cards the permanent became. Only cards exiled by this ability on this source acquire the link. Check the creature type in exile, so a manifested instant can be exiled but cannot pay or become a creature-card target.

CR 118.11, 601.2g–h and 602.2b. Ask for the creature card after producing mana. Move it using the normal cost event path before priority. A replacement can redirect the payment. Exiling the card again creates a new object that no longer belongs to the group.

CR 113.7a, 202.3, 601.2b–c and 608.2b. For a targeted return, show only affordable X values with a legal linked target, including zero. Recheck the card, link and exact mana value during resolution. An activation can resolve after its source leaves. A second permanent has a separate group.

The importer requires one printed nontoken death link, fixed mana with a single linked creature payment or a separate X cost for a single tapped return. The tests in `forge_linked_creature_cost` include a merged death, redirection, response timing, intervening changes, saved payment and unsupported scripts.
