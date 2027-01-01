# D-1077 Triggers on targeting a permanent with a creature subtype

[CR 205.3m, 308, 601.2c, 603.2c, 603.3d and 701.14](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

A Dragon permanent can be a kindred enchantment or another permanent
with that subtype. A creature filter still requires creature type. A
trigger for a spell or ability an opponent controls uses that controller
at the targeting event. The retaliatory damage does not target that
player. Choosing a fight target is a separate optional choice made while
putting the trigger on the stack.

Read the Forge `ValidTarget` spelling with an explicit battlefield zone
and recognize both placements of that zone in a creature selector.
`TriggeredSourceController` here denotes the player identified by
`SpellAbility.OppCtrl`. See `forge_targeted_subtypes`.
