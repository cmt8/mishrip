# D-2523 · Casting a remembered card and gaining its activated abilities

[Comprehensive Rules, 2026-11-06](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
Rules extracts and implementation consequences follow.

* CR 400.7, 400.7h, 601.2a and 601.2i distinguish the targeted
  graveyard object, its move to the stack and the later completion
  of casting. Remember the object on resolution, follow only its direct
  move from that graveyard to the stack, then trigger when the named
  player finishes casting it. No card-instance or name matching. A copy
  placed directly onto the stack is not cast (CR 707.10).
* CR 601.2, 601.3 and 608.2b. The permission changes where a spell may
  be cast from. It confers neither flash nor an alternative cost or
  permission to spend mana as though it had another color. Its subject
  is a legal target in any graveyard when the activation resolves.
* CR 712.8b–c. A modal card can be cast on a different nonland face.
  The face selected for the stack does not change the old snapshot.
* CR 603.7b–e, 113.7a and 603.3. Each activation creates its own
  delayed trigger. Its source is the original permanent and its
  controller is the player who controlled the resolving ability.
  The trigger can be responded to separately, even if its source has
  since left. A returned permanent is a new object.
* CR 608.2h, 611.2c, 613.1f, 602.5c and 514.2. Capture the donor's
  graveyard characteristics before moving it. Apply the resulting
  activation texts to the original source in layer 6 when the delayed
  ability resolves. Keep restrictions on each grant separate and end
  the grant at cleanup. Mana abilities count. Static and triggered
  abilities do not.
* [2019-10-04 ruling](https://mtg.wtf/card/sld/859/Havengul-Lich)
  identifies the graveyard as the donor snapshot. [Cranial Insertion,
  Back and Forth](https://www.mtgsalvation.com/articles/15151-cranial-insertion-back-and-forth)
  addresses the same card being targeted twice. Both delayed abilities
  trigger and confer distinct activation limits.
