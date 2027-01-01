# D-1375 — Worthy creature selectors

[CR 700.16](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
tests three independent qualities. A worthy creature is legendary, is red or
white or both, and lacks the Villain subtype. Additional colors do not hurt,
but having all creature types includes Villain (CR 702.73a).

CR 702.6c restricts the target of equip to a creature of the given quality
controlled by the activating player. Recheck all those conditions when the
ability resolves (CR 608.2b). The quality adds no restriction to remaining
attached once equip resolves.

Represent this as a conjunction of existing selector tests evaluated on
current characteristics. Restrict this translation to a Creature head and
reject combinations needing a second positive color condition.
