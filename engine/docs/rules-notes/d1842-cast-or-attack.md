# D-1842 Apply casting and attacking restrictions using each opponent’s turn history

CR 508.1c, 508.1k and 508.4. A restriction can prevent declaring
attackers after a cast. A player who declared an attacker counts for the
rest of that turn, including attacks on planeswalkers or battles and
creatures that left combat. A creature entering attacking was never
declared. Only the player making the declaration is affected.

CR 601.2i, 601.3, 608.2i and 611.3a. Count casts even if the spell has
left the stack or the restriction arrived later. Playing a land remains
legal. Removing the source restores permission immediately. Existing
per-player histories reset with each turn, including extra turns.

Only unconditional opponent restrictions with the indicated history
qualifiers are recognized. Filters on the spells, different players and
other time windows remain unsupported.
