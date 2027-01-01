# D-164 — Looking at a permanent sacrificed to pay a cost

CR effective November 6, 2026. Extracts from [paying and resolving
abilities](601-casting-602-activating-605-mana.md), [copies](707-copies.md),
[mana value](712-double-faced-cards.md) and [variables](608.2h-its-controller-that-player.md).
Also see [Forge recorded payments and numeric expressions](../forge/script-format.md)
§§3.2 and 6, and the [signed power example](d128-attackers.md).
Tests in `crates/harness/tests/forge_sacrifice_amounts.rs`.

> 601.2h The player pays the total cost. First, they pay all costs that don’t involve random elements or moving objects from the library to a public zone, in any order. Then they pay all remaining costs in any order. […]

> 602.2b The remainder of the process for activating an ability is identical to the process for casting a spell listed in rules 601.2b–i. […]

> 608.2h […] If the effect requires information from a specific object, including the source of the ability itself, the effect uses the current information of that object if it’s in the public zone it was expected to be in; if it’s no longer in that zone, or if the effect has moved it from a public zone to a hidden zone, the effect uses the object’s last known information. […]

> 707.10. […] Choices that are normally made on resolution are not copied. If an effect of the copy refers to objects used to pay its costs, it uses the objects used to pay the costs of the original spell or ability. […]

> 202.3. The mana value of an object is a number equal to the total amount of mana in its mana cost, regardless of color.

> 202.3e When calculating the mana value of an object with an {X} in its mana cost, X is treated as 0 while the object is not on the stack, and X is treated as the number chosen for it while the object is on the stack.

> 605.5b A spell can never be a mana ability, even if it could put mana into a player’s mana pool when it resolves. […]

- Choose the cost's sacrifice after mana abilities, using the normal
  payment choices. Capture the characteristics of the chosen permanent
  or sacrificed source immediately before it leaves. They include
  continuous effects, counters and copied values. A token still counts.
- The characteristics belong to the spell or ability that paid the cost.
  Use them for the rest of the chain and its copies, even if the original
  permanent's card has moved again. For a cost offered as a trigger
  resolves, each copy offers and records its own payment.
- `Sacrificed$CardManaCost` measures the permanent's mana value.
  Calculate totals from the actual sacrifices before converting signed
  power and toughness to nonnegative amounts. A card put into a graveyard
  by an instruction outside a cost is not in this list.
