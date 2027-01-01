# D-1759 — Exile a targeted graveyard without shuffling a library

CR 602.2b and 601.2c,h. The ability targets a player, even when that
player has an empty graveyard. Tap and sacrifice as costs, then before
priority put the death trigger on top (CR 603.3, 603.6c, 603.10a). On
resolution the former controller decides whether to pay the mana and
draw. When the original ability resolves, check target legality again
and exile that player's entire graveyard as it then exists, including
the sacrificed artifact if applicable (CR 608.2b,c). Neither ability
instructs anyone to shuffle (CR 701.24).

D-250 correction for Nihil Spellbomb. In pinned Forge 3d5c95bc,
ChangeZoneAllEffect.java lines 210–214 applies Shuffle to each target,
including with an exile destination. That would reorder a library and
trigger shuffle abilities without an instruction to do so. Remove just
that flag for the verified source and Oracle pair. A new revision of
either input needs review. Keep unreviewed shuffle-to-exile scripts
blocked.
