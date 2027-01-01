# D-1018 — Compare current creature stats to a count before a mass move

CR 608.2h takes game information at the point an instruction applies.
A mass move therefore uses one count of qualifying permanents, or one
hand size, before any of those permanents change zones. CR 613.1 and
613.4 supply the actual power or toughness after all layers. CR 107.1b
compares signed values, so a negative power can be less than an empty
hand's size. The test can be strict or inclusive. These are filters,
with no targets or choices (CR 115.10). Return qualifying creatures
to their owners' hands even when controlled by someone else (CR 400.3).

Keep the comparison on the battlefield move. Restrict it to one
creature filter and an independently evaluable count. It cannot be
carried into an off-battlefield search, a target filter, or a continuous
effect. The normal simultaneous movement and replacement paths handle
the selected permanents.
