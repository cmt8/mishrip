# D-2106 — Pay the untap symbol on mana conversions

CR 107.6, 302.6 and 602.5a apply the continuous-control and haste
rules to the untap symbol. The creature must be tapped to pay it.
Paying an activation’s mana price and untapping happen before adding
the mana, with no priority in between (CR 602.2b, 605.3). This is not
tapping for mana under 106.12. Normal triggered abilities that see an
untap wait for the next priority check.

An untap replaced by removing a stun counter still pays the cost
(CR 118.11, 122.1d). With N removable stun counters the initial
tapped status therefore funds N+1 activations before any retap.
A prohibition on removing stun counters can keep the source tapped.
Share the capacity across all conversions of one permanent. An outer
untap payment must preserve the last tapped use.

Use the [D-252b conversion bounds](d252b-mana-filters.md) and
[D-534 cost rules](d534-untap-payments.md). As in D-066 discovery
does not speculate about generating future tap and untap cycles or
using a planned conversion to fund another conversion. With priority
the player can activate in the desired order and float the mana.
