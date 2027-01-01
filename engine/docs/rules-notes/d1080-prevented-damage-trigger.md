# D-1080 Trigger from the amount actually prevented on this permanent

[CR 113.7a, 115.4, 120.4, 603.12, 608.2b, 608.2h and 615.5–7](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

The ability prevents damage to its source and creates a reflexive
trigger only for the amount actually prevented this way. Several
sources dealing damage simultaneously give one total for this
recipient. Damage that can't be prevented doesn't create the trigger.
Separate damage events give separate triggers.

Use Forge's `ImmediateTrigger` only for the complete replacement
chain on that permanent, with a single target chosen at trigger
placement. All players, creatures, planeswalkers and battles except
the source are eligible before ordinary targeting restrictions.
Countering that ability, removing the source or removing the target
are independent responses. The new damage is noncombat damage.

Tests in `forge_prevented_damage_trigger`.
