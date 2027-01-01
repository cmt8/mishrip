# D-1564 Price attacks by counters on each attacker

CR 603.3d, 601.2c, 608.2b (2026-11-06). A trigger offering up to
one target creature per player may choose none for any of them.
Keep the corresponding player with each selected target. Recheck that
creature's controller before putting the counters on the remaining legal
targets. The source's controller chooses every target.

CR 122.1, 508.1b–d, 508.1h–j. Count each counter of every kind on
the creature attacking the specified destination. A creature with two
+1/+1 counters and one charge counter costs three generic mana in this
instance. Counters on the ability's source, on other attackers and on
the attacked permanent do not affect its cost. An attack against a battle
is distinct from attacking its protector or one of their planeswalkers.

Forge's `RememberingAttacker` binds this specific count within
`CantAttackUnless`. Do not grant remembered-object expressions a
general static binding. The existing declaration solver exposes each
destination's price and locks the total before mana abilities are used.
