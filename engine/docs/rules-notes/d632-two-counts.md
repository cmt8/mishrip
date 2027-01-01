# D-632. Adding two counts

[CR 109.2, 109.4, 111.6, 608.2h, 611.3a, 613.4c and 613.8](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
Adding two counts differs from counting the members of a union.
An artifact creature contributes twice to the sum of the number
of artifacts and the number of creatures. The two filters and zones
can differ. On the battlefield use control and include tokens. In a
graveyard count cards, respecting ownership. Evaluate both against
the same game state when the instruction resolves.

Continuous effects use the current layer view for both counts as
objects change zones, types, control or abilities. Keep both sets
of dependencies. Exclude tests that would ask for power or
toughness while that characteristic is still being determined.

CR 709.4. In a graveyard a split card has the combined characteristics
of both halves. The pinned Runechanter’s Pike script adds instant and
sorcery counts. The Oracle instruction counts matching cards once,
so use a single union under the D-250 input checks.
