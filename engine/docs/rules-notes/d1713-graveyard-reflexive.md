# D-1713. Exiling the source of a graveyard trigger for a reflexive trigger

See [casting with a graveyard watcher](d1646-graveyard-cast-mill.md), [CR 603.12](d106-reflexive-and-lasting-triggers.md), [CR 202.3](d204-spell-mana-value.md) and [CR 108.4a, 113.6m, 118.3, 118.12, 400.7 and 603.3a](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

- A graveyard ability that moves its own card works in that zone. Test the owner against the spell's caster at cast time. Check the spell's actual colors and its mana value on the stack, including X. A copy placed directly onto the stack does not count.
- Exiling the source from your graveyard is an optional payment on resolution. Only the same object in the paying player's graveyard can pay it. An object that left and returned cannot pay, nor can an opponent controlling a copy of the trigger exile your card from your graveyard.
- Paying creates a distinct reflexive trigger. Players may respond before its effect resolves. Evaluate the set of permanents and their controllers when the effect resolves. Declining or being unable to pay creates no trigger.
