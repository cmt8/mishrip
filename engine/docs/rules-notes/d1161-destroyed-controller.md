# D-1161 Count destroyed permanents by last controller

[CR 108.3, 111.8, 608.2h, 614.6, 700.4 and 701.8](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt), [destruction and its replacements](d544-destroyed-values.md).

Finish each destruction attempt before calculating the amount. Include creatures destroyed despite a replacement changing their destination. Exclude creatures protected by indestructible, regeneration or a shield counter. Use each object's final controller on the battlefield. This can differ from the owner whose graveyard receives the card. Destroyed tokens count before the next state-based actions.

Only the result of the preceding destruction batch supplies the controller test. See `forge_destroyed_controller`.
