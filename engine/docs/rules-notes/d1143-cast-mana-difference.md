# D-1143 Comparing mana spent with a spell's mana value

Comprehensive Rules, November 6, 2026. See [casting](601-casting-602-activating-605-mana.md),
[cast payments](d290-mana-spent.md) and [thresholds](d340-cast-payment-checks.md).

- CR 107.3a–b, 202.3e. The spell's mana value includes each X at its
  announced value on the stack. A waived mana cost generally forces
  X to zero. Alternative costs leave the spell's mana cost intact.
- CR 118.8–9, 601.2f–i. Count mana actually spent after alternative and
  additional costs, increases and reductions. Life, exiling cards and
  other nonmana costs contribute no mana. Neither an equal payment nor
  an overpayment satisfies a strictly smaller test.
- CR 603.4, 608.2a,h. Check at the cast and at trigger resolution. Use
  the triggering spell's mana value, with its last value if countered.
  The payment stays attached to the same cast. Life loss uses the
  positive difference. A direct copy is never cast (CR 707.10).

In Forge's `SpellCast`, `ValidSAonCard` compares the cast ability
on that card. Bind a mana-value operand only to `Count$CardManaCost`
there. Resolve the difference only when both named terms come from
the triggering spell. Tests use invented cards in
`forge_cast_mana_difference.rs`.
