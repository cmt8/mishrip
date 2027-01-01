# D-150 — Removing counters by effect

Use the [November 6, 2026 Comprehensive Rules](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and the local extracts below.

- [CR 122.1–3](122-counters.md). Counters with the same name are
  interchangeable. Removing a keyword counter can change the abilities
  of the permanent immediately. Losing all counters in a zone change is
  separate from removing them. Check the specific permanent still
  exists, even for a delayed trigger that refers back to its source.
  [CR 122.1f and 107.14](d096-player-counters.md) also cover counters
  on players. Removal can affect several different kinds at once.
- [CR 608.2b–f and 608.2h](608-resolution.md). Test target legality as
  resolution starts. Follow instructions in order. Removal is based on
  counters present when reaching this instruction. The controller of the
  resolving ability or spell makes any choices then. "Up to" includes
  zero. Removing N unspecified counters permits any mixture of kinds
  totaling N available counters. A simultaneous removal should determine
  its recipients and numbers before applying any changes.
- [CR 609.3](d115-for-each.md). If too few counters are present, do as
  much as possible. There is no removal event for a request that removes
  zero counters. Costs are different, with payment required in full
  (118.3).
- [CR 704.3–5](704-sba.md). State-based actions wait while a spell or
  ability resolves, including when removing the last loyalty counter
  or reducing toughness to zero. Use the engine's ordinary layer view
  for a later instruction and state-based actions at the usual time.

Forge CountersRemoveEffect.resolve and removeAnyType distinguish
`CounterType$ All`, `CounterType$ Any` with a count, and a named type.
`CounterNum$ All` removes the entire named kind. `UpTo` and `Optional`
have different meanings. CountersRemoveAllEffect uses `ValidCards` to
find a set, then either a number per object, `AllCounters` of one type
or `AllCounterTypes`. It defaults to the battlefield.
