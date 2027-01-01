# D-1156 Read the attacker's power during a later instruction

[CR 107.1b, 113.7a, 122.6, 603.4, 608.2c, 608.2h, 613.4c and 701.10e](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

A condition attached to a later instruction is checked when that instruction is reached. Doubling the counters first puts as many additional counters as the creature already has, subject to replacements. Power therefore includes the actual counters after that step. If the attacker left, no more counters can be put on it and the power test uses its last known information. The attacker's controller keeps the trigger even if the Aura granting it leaves.

Only a positive lower bound is translated here. Treating negative power as zero for an amount preserves this comparison. See `forge_attack_power_condition`.
