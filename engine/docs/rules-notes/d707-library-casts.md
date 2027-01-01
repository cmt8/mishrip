# D-707 — Cast a spell during a library look or reveal

Read [CR 400.2, 401 and 701.20](400-hidden-information.md),
[CR 608.2g–h](608-resolution.md), [Kaladesh release notes](https://magic.wizards.com/en/news/feature/kaladesh-release-notes-2016-09-16),
[Modern Horizons 3 release notes](https://magic.wizards.com/en/news/feature/modern-horizons-3-release-notes)
and [Descendants' Path rulings](https://mtg.wtf/card/avr/173/Descendants-Path).

* The cards stay in the library. A private look informs the
  controller. A reveal is public. A voluntary reveal is chosen
  before learning the identity of an otherwise hidden top card.
* A restriction on the resulting spell's mana value applies to
  its chosen face (CR 601.3e). A condition on the revealed creature
  card uses that card's characteristics in the library. Compare
  against the triggering spell's actual mana value, including
  its chosen X. Use its last known value if it left the stack.
* Cast immediately during resolution with the ordinary checks for
  targets and additional costs. Free casting uses the alternative
  cost and sets X in a mana cost to zero (CR 107.3b, 118.9).
  There is no land play. A declined or unavailable cast leaves
  the corresponding card among the remaining cards.
* Only then perform the final instruction (leave on top, move
  to hand, put on the bottom, or randomize the rest onto the
  bottom). Do not search or shuffle the rest of the library.

Forge PlayEffect checks the spell after PeekAndReveal. ChangeZone
and ChangeZoneAll refer only to the unplayed members of that group.
