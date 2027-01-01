# D-814 — Exchange control of two permanents

Read [target pairs](d563-paired-targets.md), [resolution](608-resolution.md)
and [control](d797-targeted-control.md).

- CR 701.12a–b (2026-11-06). Both control changes must happen.
  If both permanents have the same controller or either is missing,
  leave both alone. Use the two current controllers, including when
  neither one controls the resolving spell or ability.
- CR 115.3, 601.2c and 608.2b. Two targets of a single target word
  must be distinct. Two separate target words can name one object.
  Recheck both targets at resolution. A single legal target lets
  the spell resolve, but the illegal one prevents the exchange.
- CR 113.7a, 400.7, 611.2a,c and 613.1b. Two continuous effects
  change control in layer 2 with no duration. When the source is
  itself one of the permanents, require the original object.
  Record both effects before processing changes of control,
  including CR 302.6 and 506.4.
- Forge [ExchangeControl](../forge/effects.md) gives either two
  targets or one target plus Defined. A bare Pump link can supply
  ParentTarget. Optional permits declining on resolution.
