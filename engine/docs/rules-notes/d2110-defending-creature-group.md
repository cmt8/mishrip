# D-2110 — Modifying the defending player’s creatures

Under CR 508.3a, 508.5–5a and 310.9d, each attack event carries
its own defender. For a planeswalker that is its controller, and for
a battle it is its protector. If the attacker leaves combat, use the
defender it was attacking when it left. CR 611.2c fixes the creatures
actually controlled by that player on resolution. No creature is a
target (CR 115.1d).

Forge's PumpAllEffect calls AbilityUtils.filterListByType. For a
qualified TriggeredAttacker it first substitutes the triggering
attacker as the filter's source and rewrites that prefix as Card.
The remaining Creature and ControlledBy TriggeredDefendingPlayer
tests do not compare identity with the attacker. Bind the latter
to the existing event-relative selector.
