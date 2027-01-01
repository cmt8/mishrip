# D-482. Excess from a creature dealing noncombat damage

Under [CR 120.4a–b, 120.6, 608.2b, 702.2 and 702.19](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
an instruction can send excess damage to the damaged creature's
controller. Trample by itself applies only in combat. This one-way
instruction asks for trample as it resolves and determines the split
before replacements and prevention.

Resolve both targets. Use the source creature's power, damage keywords
and controller. Subtract marked damage from the recipient's toughness,
then cap the lethal amount at one for deathtouch. If the creature is
also a planeswalker or battle, take the smallest applicable threshold.
Indestructible and shields do not affect this calculation. Send the two
portions to the ordinary damage pipeline as one event group, with the
creature as source. Do not reassign prevented damage. The only supported
shape is one source dealing damage to one other creature in this step.
