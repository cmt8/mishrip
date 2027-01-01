# D-1850 Reflexive targeted mill after a discard

CR 603.12, 608.2c and 701.9c. The draw can precede or follow the discard. It is the actual discard that causes a reflexive ability, even when the discard is redirected to a hidden destination. As in D-2122, keep a zero value for a hidden card whose characteristics are undefined. Do not leak its identity.

CR 202.3 and 608.2h. The discarded card's mana value is fixed before players can respond to the new ability. A later zone change cannot alter that amount. Only a single unfiltered discard, a fixed draw, and the verified damage or targeted mill bodies use this binding.

`forge_discard_mill` covers a newly drawn card, target timing, a response moving the card, replay, a hidden discard and rejected changes. `forge_reflexive_discard` retains the damage, split-card and impossible-discard checks.
