# D-1823 Compare battlefield and graveyard counts

CR 109.2, 109.4, 608.2h, 611.3a, 613.4c and 613.8. Evaluate both [D-632 counts](d632-two-counts.md) as the effect applies. Each battlefield filter matches permanents, including tokens, by current controller. A graveyard filter matches cards by owner. A tie yields the shared number once. An earlier zone change can affect both operands.

Forge AbilityUtils.doXMath treats LimitMin as a floor and LimitMax as a ceiling. A floor selects the greater operand. A ceiling selects the lesser. Both selectors participate in text changes and layer dependencies. Reject cyclic references, unresolved names, unsupported zones, arithmetic where a count is required and recursive power or toughness tests in static bonuses.
