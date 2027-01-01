# D-1471. A printed spell price with X greater than zero

CR 107.3a–b, 601.2b–c, 601.2f–h. The caster chooses X before
choosing targets. If a spell says X cannot be zero, require a
positive payable choice even in the initial preview. An effect
casting it without paying its mana cost would fix X at zero, so
that permission cannot cast it. A discount can reduce the total
price to zero without changing X.

CR 707.10 and 608.2c. The spell and its copies keep the announced
X through resolution. See [upper bounds](d799-x-player-limit.md)
and [mana value](d204-spell-mana-value.md).

Accept only a single leading XMin1 followed by the complete
printed mana cost and a bound paid X. Require a fixed ordinary
spell layout. Leave mismatched colors, other minima and alternative
spell prices to separate validation.
