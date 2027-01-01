# D-396 — Activate as though a creature had haste

[Comprehensive Rules effective November 6, 2026](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
See [tap costs](d087-tap-costs.md), [activation rules](d109-cast-and-activation-rules.md)
and [haste](d324-mana-haste.md).

* CR 302.6, 602.5a, 605.1a, 605.3 and 702.10. A tap symbol
  in a creature's activation cost is restricted by when the
  creature came under its controller's control. This includes
  activated mana abilities, both at priority and when paying
  costs. Effects tapping another creature are distinct.
* CR 609.4. A permission to activate as though a creature had
  haste changes only that action. It doesn't grant the keyword
  or enable attacks. A prohibition on activation still prevails
  and a tapped permanent cannot pay a tap cost (CR 101.2, 118.3).
* CR 109.5, 611.3a and 613.1b,f. Read which players have the
  permission from current abilities and controllers. Where the
  text excludes the source, apply this by object identity.

Forge's Card.isAbilitySick checks the ordinary restriction and
then consults StaticAbilityActivateAbilityAsIfHaste.canActivate.
This tests ValidCard on the creature whose ability is being used.
