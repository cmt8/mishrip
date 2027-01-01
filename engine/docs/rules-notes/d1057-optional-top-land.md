# D-1057 Private one-card looks with an optional land entry

See [CR 400.2, 401 and 701.20e](400-hidden-information.md),
[D-331](d331-private-looks.md) and [D-753](d753-dig-battlefield.md).

The attack trigger for the equipped creature is mandatory. Only its
controller looks at the top card. A qualifying card can be put onto
the battlefield tapped. That move is subject to entry replacements
and does not use a land play. There is no public reveal, search,
shuffle or movement of a card left on top.

Forge’s DigEffect uses ForceRevealToController to show the player the
card before asking whether to proceed. Translate these prompt fields
together for a one-card private look. Keep the existing private choice
even when the card is ineligible.
