# D-1167 Personal scry and surveil triggers

For [CR 701.22, 701.25, 101.4 and 603.2](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt) (2026-11-06), a zero instruction does nothing. A positive one still completes with an empty library. Scry and surveil choices precede the moves. One action can involve many cards but completes only once per player. Detect it after the library arrangement and any graveyard moves, before proceeding with later instructions. Library cards that stay in that library retain their identity (CR 400.7).

Forge’s Scry and Surveil modes here require ValidPlayer You and a battlefield trigger. ScryNum counts the cards seen, including cards left on top. FirstTime, ToBottom, counts of cards sent away and other players’ events stay unsupported. The paired Secondary line uses one ability. The private split and ordering steps survive a save. Only the decision maker sees their cards.

See `forge_scry_trigger` and the library cases in `forge_features`.
