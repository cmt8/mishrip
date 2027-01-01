# D-340 — Payment thresholds on cast triggers

Comprehensive Rules, November 6, 2026. See
[casting](601-casting-602-activating-605-mana.md),
[trigger timing](603-triggered-abilities.md),
[resolution](608-resolution.md) and
[cast payment facts](d290-mana-spent.md).

- CR 601.2f–i, 118.8–9. Count mana actually paid for the spell
  after all adjustments. An alternative cost that waives the mana
  cost can still require mana for additional costs. A spell with a
  nonzero mana value can be cast for no mana.
- CR 603.4, 608.2a,h. An intervening if about that payment is
  checked on the event and again as the trigger resolves. The
  event's payment remains known after the spell or the source
  leaves. A trigger countering the spell can affect only that
  object on the stack.
- CR 707.10. A spell copied directly onto the stack was never cast.
  A copy of an ability uses the payment of the same triggering cast.

Forge `SpellCast.ValidSA` filters the spell ability, as in
[§1.7.4](../forge/triggers-statics-replacements-keywords.md) and
[spell-ability properties](../forge/script-format.md). See
`tests/forge_cast_payment_checks.rs`.
