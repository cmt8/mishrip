# D-2577. Each player other than the caster copies a spell

[CR 101.4, 405.3, 601.2i, 608.2h, 707.10 and 707.10c](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [Hive Mind rulings, October 1, 2009](https://mtg.wtf/card/sld/822/Hive-Mind).

Take the caster from the cast event. Exclude that player even if
the original spell changes controller. Each other player still in
the game copies the spell in active-player, nonactive-player order.
The triggered ability is controlled by one player but the copies
have different controllers. For each controller apply the ordinary
copy restrictions and replacements and finish their target choices
before moving to the next player.

Copying is mandatory even for an untargeted spell. Choosing new
targets is optional. Copies inherit X, modes and other copiable
casting decisions, create copy events and do not count as casts.
They resolve in reverse stack order. A departed spell's last known
information can supply a nontargeted copy during resolution.
