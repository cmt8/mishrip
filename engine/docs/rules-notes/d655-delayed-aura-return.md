# D-655. Return a creature now and its Aura next end step

[CR 110.2a, 400.7, 603.7a–c, 603.7e, 608.2c and 800.4b](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[CR 400.7f](d170-aura-returns.md) and [CR 303.4e–i](303-auras-613-control.md).

The death trigger follows the creature card into its owner's graveyard
and the original Aura into its own graveyard, including a move during
the next state-based actions. The first instruction returns the creature
under its owner's control. Remember the new permanent actually created.

The one-shot trigger at the beginning of the next end step has the
original source. Its controller is the player who controlled the death
trigger as it resolved. The instruction to return the Aura specifies
no other controller, so this player puts it onto the battlefield under
their control. The instruction specifies the exact object to enchant.
It has no target and cannot choose a different creature. If that object
is absent or no longer legal the Aura stays in its zone. A later visit
to the same zone by either card is a new object.
