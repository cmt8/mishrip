# D-1784 — Entry and attack triggers returning a graveyard card

CR 108.4a, 113.6m and 400.7 let an ability moving its own card from a
graveyard function there. The owner controls that trigger. Returning the
card to the same graveyard in response creates a different object. An
optional mana cost is paid on resolution (CR 118.12), and no payment
authorizes moving a different card.

CR 603.2c, 603.6a and 508.3 distinguish each creature attacking from a
player attacking with one or more matching creatures. A commander's
designation and ownership persist through control changes (CR 903.3).
A trigger watching your commander sees that card even when another player
controls it. An ability watching you attack needs your declaration.
An intervening graveyard count must pass both checks in CR 603.4. The
returning card counts while in its owner's graveyard.

Under CR 508.4 the entering creature's controller picks a legal defender
when none is specified. It enters attacking, bypassing declaration and
attack costs. It doesn't cause attack triggers itself. See
[attacking entries](d1779-reveal-attacker.md).

CR 603.7b,d–e and 113.7a. The battlefield trigger scan also visits
recurring delayed abilities from spells that already left the stack.
Preserve which scan supplied each ability. Looking up a departed
source object cannot determine where such an ability functions.
See [delayed triggers](d106-reflexive-and-lasting-triggers.md).
