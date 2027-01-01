# D-1887 Exile dying permanents with counters and count the defender's marked cards

CR 614.6, 700.4. Test the dying permanent and its controller before
the move. Changing its destination to exile prevents a death. The
new object gets just the specified counter. The explicit Forge
follow-up must refer to the remembered card, give it one counter,
then clear that memory.

CR 108.2, 111.6, 122, 406, 508.5 and 608.2h. The attack determines
the defending player. At resolution count that player's cards still
in exile with at least one matching counter. Extra counters on the
same card do not increase the count. An object's owner and counters
do not depend on its face. Do not count tokens or spell copies.

The condition in [D-1883](d1883-dungeon-mana.md) checks for an actual
dungeon completion at the trigger and again on resolution (CR 603.4).
