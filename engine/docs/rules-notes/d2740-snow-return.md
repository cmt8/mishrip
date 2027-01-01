# Graveyard return limited by spent snow mana (D-2740)

The [Kaldheim release notes](https://magic.wizards.com/en/news/feature/kaldheim-release-notes-2021-01-22)
clarify that Blood on the Snow's mode is chosen while casting (CR 601.2b,
700.2a). Whichever type was chosen, the spell destroys matching
permanents and then returns a qualifying card from the caster's graveyard.
The return doesn't target. Choose at resolution after destruction,
including a newly destroyed permanent that reached the graveyard
(CR 608.2c–d, 701.8a). The second instruction still applies when no
permanent was destroyed. If no card qualifies, it does nothing (CR 609.3).
No player gets priority and no state-based action is performed between
the two instructions (CR 704.4).

Count units of mana from snow sources actually spent to pay for the
spell, independently of color (CR 107.4h, 601.2h). A copy duplicates the
mode but wasn't cast and has no such payment (CR 707.10). The bound
can therefore be zero. A card with mana value zero can still qualify.
X in a graveyard card's mana cost contributes zero (CR 202.3e).
