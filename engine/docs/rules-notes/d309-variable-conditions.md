# D-309 — Comparing counts in triggers and instructions

Comprehensive Rules effective November 6, 2026. See [triggers](603-triggered-abilities.md),
[resolution](608-resolution.md), [devotion](402-305-401.5-rules-about-players.md),
[the library](701-search-scry-surveil-library.md), [private looks](400-hidden-information.md)
and [wins by effect](d193-game-end.md).

- CR 603.4, 608.2a. An intervening condition about the player
  whose step began compares that player's permanents to those of
  the trigger's controller. Check both counts when the step starts
  and again as the ability would resolve. A tie fails a strict test.
- CR 603.4, 608.2c, 608.2h. A condition on a later instruction
  is tested only when that instruction is reached. Changing
  devotion before resolution affects the number of cards seen and
  the comparison. A private rearrangement during resolution changes
  neither devotion nor the size of the library.
- CR 700.5–5a. Devotion counts matching mana symbols in the costs
  of permanents currently controlled. For two colors a hybrid
  symbol with both colors contributes once.
- CR 401.4, 701.20e, 609.3. Look privately at as many cards as
  possible, even when the library is short. A choice of up to one
  may be zero. Put the remainder back in the order instructed.
  No card is drawn. Do not cap the original comparison value by
  the number seen.
- CR 104.1, 104.2b. A win instruction ends play immediately. With
  zero cards in the library, devotion of zero is sufficient for
  an inclusive comparison.

Forge's [numeric checks](../forge/script-format.md) permit the
right operand of SVarCompare and ConditionSVarCompare to be an SVar.
The [Dig defaults](../forge/effects.md) put the remaining cards at
the bottom of the library. See tests in forge_variable_conditions.rs.

- CR 102.3, 402, 611.3a, 613.1, 800.4. Compare your hand to
  each opponent still playing. Use the controller of the effect
  in the current layer walk. Drawing a card or casting a spell
  can change that comparison immediately. See [D-142](d142-comparisons.md).
