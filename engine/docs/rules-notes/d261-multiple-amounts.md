# D-261 — Different quantities in one resolution

[CR 608.2c,h](608-resolution.md), [CR 107.3](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [Forge amounts](../forge/script-format.md).

- Resolve instructions in order. Different expressions in one ability
  may need information at different times. A count of a player's hand
  after a draw includes the new cards. A count of a tribe or color
  may differ from an earlier count, even for the same player.
- Preserve a shared X determined by the first instruction that uses
  it. A different, single-use expression belongs on the instruction
  that needs it. It must not overwrite or recalculate the shared X.
  For a power and toughness pair, read both before applying the effect.
- A second shared binding, a value written by an unimplemented effect
  and an expression that would consume X after replacing it require
  different translations. Leave them blocked.

[CR 107.1b, 613.4b](d119-base-pt.md). Copying the source's
power and toughness as the new base values can yield negative
numbers. Use its current or last known characteristics and preserve
both signed values in the fixed effect. Later changes to the source
do not change the result.
