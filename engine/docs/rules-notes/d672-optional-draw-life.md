# D-672. Reward players who drew during an optional group draw

[CR 101.4, 121.2c, 121.3–6, 608.2c–e, 614.6 and 119.9](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
See [D-663](d663-optional-hand-redraw.md) for the choices and
[D-591](d591-drawers.md) for the record of actual draws.

Collect choices in active-player order, announcing each answer. A player
who cannot draw cannot choose to draw. An empty library does not prevent
choosing to draw. Wait for the last response before starting the draws.

Take a snapshot of each player's draw count for this turn. After all
chosen draws and replacements, apply one gain to each player whose
count increased, in a single batch. Draws replaced by several draws
still give only one gain per drawer. A player who received a redirected
draw qualifies even if they declined their own. A player who dredged
or attempted an empty draw did not draw that card. The gain concerns
the players, so it does not depend on identifying any cards in a hand.
Check state-based actions after resolution.
