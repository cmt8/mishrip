# D-1147 Entry counters for mana spent from a source type

Comprehensive Rules, November 6, 2026. See [mana provenance](d509-mana-sources.md),
[casting](601-casting-602-activating-605-mana.md) and
[replacement effects](614-616-replacement-prevention.md).

- CR 106.3, 106.6, 113.7a. Use the mana source's types as the
  mana was produced. A sacrificed source uses its last known
  characteristics. A change of mana type does not change the
  source. Multipliers increase the number of units, while mana
  from a separate trigger has the trigger's own source.
- CR 601.2h–i. Count the qualifying mana actually spent, including
  additional costs. Mana left in the pool or spent on other costs
  contributes nothing. A cast still remembers its payment if
  the replacement becomes active after casting.
- CR 400.7d, 614.12, 614.16, 616.1. Match the entering permanent
  and read its own spell payment. Apply counter replacements to
  the resulting entry. Other entries and copies placed directly
  on the stack (CR 707.10) have no such payment.

The Forge `ETBReplacement` must add counters to `ReplacedCard`.
Supported source types are artifact and creature. Invented tests
in `forge_entry_mana_source.rs`.
