# D-2572. First declaration meeting a power threshold

[CR 508.1, 508.3d, 508.4, 603.2–4, 500.8 and 613](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and the [Desert Were-Worm ruling of June 29, 2026](https://mtg.wtf/card/hob/92/Desert-Were-Worm).

An event qualified by “for the first time each turn” looks at what
has happened in the turn. The first attack may be too small. A later
one can qualify, including in an extra combat. Once the threshold
has been reached, a new source or a countered trigger does not start
a new history. Each copy of the ability present at the qualifying
event can trigger.

Record the greatest total power of a declaration this turn. In the
supported games only the active player can declare attackers. Sum
their current signed powers together after declaration, excluding
creatures put into combat attacking. Attack triggers that raise power
later do not count. Compare the previous and new maximum once for
each threshold. Start fresh on ordinary and extra turns. No history
is needed in games without a card using this event.

The Forge switch plus two reset triggers encodes a limit at the
source level. Require the full script shape and the printed
first-occurrence condition. Apply the printed event rule even when
the permanent enters later or its ability was countered. Untapping
and granting a combat still happen only when the trigger resolves.
