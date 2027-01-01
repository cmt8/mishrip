# D-1275. A private look or public reveal of a random card

CR 402, 603.7, 608.2b–c and 701.20a/e. Choose uniformly among the
player's current hand using the engine's random action. The card stays
in the hand. A public reveal identifies the card for everyone. A
private look tells only the player who looks (and a player controlling
them) which card was seen. Even the hand owner should not learn which
of their cards was selected. Avoid sending a trackable hand object for
a private sample.

A player with an empty hand is still a legal target. Do nothing for
that instruction, then schedule any following draw normally. A
delayed draw at the next turn's upkeep is independent of the source
being sacrificed.

The reviewed import for Urza's Bauble changes the public reveal API
to a private hand look. Keep the random selection and delayed draw.
