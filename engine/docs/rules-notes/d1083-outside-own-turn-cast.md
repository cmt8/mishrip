# D-1083 Watching players cast spells outside their own turns

[CR 102.1, 117.4, 500.2, 601.2i, 603.4, 707.10 and 800.4j](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

The trigger checks whether it is the caster's turn. A player casting
during an opponent's turn qualifies even when that player controls the
trigger. In multiplayer a third player's spell can qualify as well.
If the active player has left, it is no remaining player's turn.

The caster cannot become active before resolution. Ending the turn
clears the stack, and a new turn can't begin through ordinary priority
while this is pending. Damage or draw instructions refer to the
original caster without targeting them.

Require Forge's unrestricted spell event, the nonactive caster filter
and no ordinal or copy clause. See `forge_outside_own_turn_cast`.
