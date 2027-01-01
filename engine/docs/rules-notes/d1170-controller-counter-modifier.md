# D-1170 Fix each creature’s bonus or penalty from its controller’s counters

CR 122.1, 608.2c, 608.2h, 611.2c, 613.4c and 704.4 (2026-11-06). Earlier instructions such as giving opponents poison counters finish with any replacements before the modifier begins. Count each creature’s current controller’s counters, including those they already had. A prohibition can leave the total unchanged. This is one simultaneous effect. Changing a controller or a counter total later cannot change the modifier, and newly arriving creatures are outside its set.

Forge uses `RepeatPlayers` and `PumpAll` with a `Creature.RememberedPlayerCtrl` selector. Require both signed stat amounts to reference the same `PlayerCountRemembered$Counters` expression, for a supported counter type. The default duration is end of turn. Reject mixed player references, extra clauses, differing multipliers and unsupported counters. See `forge_controller_counter_modifier`.
