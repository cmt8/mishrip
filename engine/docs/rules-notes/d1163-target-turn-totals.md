# D-1163 Target player’s damage and life loss this turn

CR 115.1, 603.3d, 603.5, 608.2b–d and 608.2h (2026-11-06) require targets on announcement even when the actions are optional. Check the target before deciding whether to do any of them. Read its current total at the instruction, including intervening responses. As in [D-663](d663-optional-hand-redraw.md), a player may discard an empty hand. A draw of zero draws nothing. A draw limit prevents choosing a combined discard and redraw that exceeds the remaining allowance ([CR 121.1 and 121.3](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)).

CR 119.3–4, 120.3–4 and 615.6 distinguish damage dealt after prevention from gross life lost. Infect damage contributes to damage even without losing life. Losing life directly or paying life contributes only to life lost. Subsequent life gain never undoes a loss. Use the engine’s existing public turn histories, including [D-362](d362-damage-totals.md).

The targeted-player operand requires exactly one player or opponent in the current mode. A draw with Defined You keeps its controller as the drawer. A targeted loss applies to that player. Do not transfer the data to an unrelated target or read an optional group as one player.
