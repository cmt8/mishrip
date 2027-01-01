# Ordered top-card damage and play permission (D-2728)

The [Commander Legends release notes](https://magic.wizards.com/en/news/feature/commander-legends-release-notes-2020-11-06)
for Soulfire Eruption clarify how CR 608.2f and 101.4 apply here. The spell
controller visits the active player and each other player in turn order.
A group comprises the player and permanents they control among the legal
targets. Within each group the spell controller chooses which one to process
next, after seeing the result for the previous one. This is a resolution choice,
distinct from choosing targets while casting (CR 601.2c, 608.2d). The specified
permanents are creatures and planeswalkers. The broad script target class by
itself would incorrectly include battles. Check legality once as resolution
begins. Skip illegal targets. A spell that chose targets and lost all of them
doesn't resolve, while choosing none is legal (CR 608.2b).

Exile one top card for each remaining target, then determine damage from that
card's mana value in exile (CR 608.2c, 202.3). Exhausting the library leaves
no card and deals no damage, with no failed draw. A mana value of zero also
deals no damage (CR 120.8). Revealing a new top card under an independent
effect during resolution is immediate (CR 401.5). Pending triggers and
state-based actions wait until the spell finishes (CR 117.5).

A single permission covers the exiled objects through the end of the
controller's next turn (CR 611.2a, 514.2). A zone change ends its application
to that card (CR 400.7). Playing each one still follows the usual timing,
land limits, and payment rules (CR 305.2, 601.2, 701.18b).
