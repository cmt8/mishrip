# D-1783 — Damage a random opponent or a planeswalker they control

CR 603.2, 601.2i and 603.3 put a first-spell trigger above the spell
even on another player's turn. Use the actual spell's mana value, including
every X on the stack. If countered, use its last value under 608.2h.
See [CR 202.3e](d204-spell-mana-value.md).

CR 115.10 and 608.2c–d make both selections untargeted during resolution.
First choose randomly among the opponents still playing, with the same
chance for each opponent. Then the ability's controller chooses between
that opponent and any of their current planeswalkers. Hexproof and shroud
don't affect these choices. Resolve damage from the ability's source with
ordinary replacement and prevention effects, using its last known values
if needed. See the [2020-11-10 rulings](https://m.mtg.wtf/card/c16/49/Vial-Smasher-the-Fierce).

D-250 review for Vial Smasher the Fierce. The pinned Oracle text includes
the planeswalker choice. The script's ChoosePlayerEffect only stores the
randomly chosen player. Its DamageDealEffect reads Defined ChosenPlayer
without offering that player’s planeswalkers. Replace only that field with
the same API's PlayerChoices and CardChoices describing the two legal
groups. Both source fingerprints must match. The scripted choice names
no targets and the patch does not implement a general redirection rule.
