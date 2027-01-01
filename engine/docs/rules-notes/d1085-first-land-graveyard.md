# D-1085 The first graveyard event containing a land card each turn

[CR 111.1, 400.7, 603.2c, 603.6c, 603.10, 614.6 and 712.8a](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

A card entering a graveyard from anywhere is checked there. Its former
types on the battlefield don't matter. Ignore tokens, copies of spells
and cards exiled instead. Use the owner's graveyard even when another
player controlled the old object.

The first actual arrival identifies the entire event. Other cards in
the same batch don't generate additional triggers. An ability acquired
after the first event cannot observe another as the first. Removing that
card doesn't reset the history. A new turn does.

The adapter supports the grouped event for a land card you own, from
anywhere, with no reference to a count or particular card. See
`forge_first_graveyard_land` for multi-card milling, history, visibility,
replacement and save/restore tests.
