# D-1145 Spending mana only on costs with an X symbol

Comprehensive Rules, November 6, 2026. See [casting](601-casting-602-activating-605-mana.md)
and [resolution](608-resolution.md). See also the
[November 2017 rulings on costs containing X](https://www.mtg.wtf/card/ima/206/Rosheen-Meanderer).

- CR 106.6, 107.3a, 118.8–9, 601.2b,f–h. The chosen total
  cost includes the mana cost or the chosen alternative, plus
  additional costs. A mana symbol {X} anywhere in that cost
  qualifies even at X = 0. Eligible mana may cover the fixed
  portion too. A printed {X} replaced by a fixed alternative
  no longer qualifies. This differs from asking whether the
  spell itself has {X} in its mana cost (CR 118.9c).
- CR 602.2b. Use the activated ability's cost, independently
  of the mana cost or other abilities of its source.
- CR 107.3f, 118.12, 605.3a. Paying {X} on resolution qualifies
  even when a previous instruction supplied the value. Paying
  X life or any amount of a named color has no {X} mana symbol.

Forge `RestrictValid$ CostContainsX` is accepted alone. Invented
examples in `forge_x_cost_mana.rs`.
