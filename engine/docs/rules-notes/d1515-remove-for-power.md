# D-1515. Remove up to X counters and gain power

See [D-150](d150-remove-counters.md), [D-984](d984-counter-removal-results.md), [Forge RemoveCounter](../forge/effects.md) and CR 107.3, 107.4f, 601.2, 602.2, 608.2b–d, 608.2h, 613.4c.

- Choose X, a permanent and the cost payment during activation. At resolution, skip illegal targets. The controller may take zero to X counters of any removable kinds from the permanent. Even the last possible counter may be left in place.
- Use the ordinary removal event and then count how many counters the permanent actually lost. Apply that power increase to the source until end of turn. If it left, the ability still removes the counters. Returning does not make the new object the source.
- D-250. The pinned Hex Parasite script lacks the optional quantity flag. The imported remove effect would require a positive choice while a removable kind remains. Only the exact reviewed script and Oracle wording receive the missing flag.
