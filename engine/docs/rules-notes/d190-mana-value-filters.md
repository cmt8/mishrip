# D-190 — Mana value comparisons worked out on resolution

CR effective November 6, 2026. See [variables and searches](d082-top1000.md),
[the source and paid costs](d164-sacrifice-amounts.md),
[resolving a spell or ability](608-resolution.md),
[casting as an effect resolves](d103-play-permission.md), and
[Forge filter syntax and expressions](../forge/script-format.md) §§5–6.
Tests in `crates/harness/tests/forge_mana_value_filters.rs`.

> 202.3. The mana value of an object is a number equal to the total amount of mana in its mana cost, regardless of color.

> 202.3e When calculating the mana value of an object with an {X} in its mana cost, X is treated as 0 while the object is not on the stack, and X is treated as the number chosen for it while the object is on the stack.

> 608.2h […] If the effect requires information from a specific object, including the source of the ability itself, the effect uses the current information of that object if it’s in the public zone it was expected to be in; if it’s no longer in that zone, or if the effect has moved it from a public zone to a hidden zone, the effect uses the object’s last known information. […]

- CR 107.3a, 608.2c,h, 707.10. An announced X stays with the spell,
  including a copy. Evaluate the comparison at the instruction that
  uses it. When a choice or group effect uses a quantity, calculate it
  once for the group. Use current information for a source still on the
  battlefield and its last known characteristics after it leaves.
- CR 601.2h, 602.2b, 608.2h. A reference to a permanent sacrificed as
  payment looks at the permanent just before it left. A resolving
  trigger offering a payment uses that payment's own record. Require a
  relevant sacrifice cost and the branch that actually paid it.
- CR 202.3, [701.23a–b](701-search-scry-surveil-library.md), 608.2d. An equality test excludes both cheaper
  and costlier cards. A strict upper bound of zero has no matches. A
  hidden library search with a stated quality can fail to find even
  where a qualifying card exists. Apply the filter before offering
  choices and preserve the existing reveal and shuffle instructions.
- CR 107.3b, 601.3e, 608.2g. A restriction on the spell a player may
  cast for free is tested on the proposed spell face. The resolving
  effect's own X can set the upper limit. A spell being cast without
  paying its mana cost must choose zero for its own X in that cost,
  absent a separate definition of X.
- [CR 122.6, 614.1c, 614.16](614-616-replacement-prevention.md).
  A card found and put onto the battlefield with additional counters
  has the counters as it enters. They participate in the same move,
  including counter replacement effects. A later placement could
  instead change which abilities trigger.
- [CR 608.2b,h](d142-comparisons.md). A test on the sole existing
  target that limits what an instruction will do is checked on
  resolution. The comparison does not restrict target selection.
  Apply this interpretation only if type checks in the test are
  already required by the target filter.
