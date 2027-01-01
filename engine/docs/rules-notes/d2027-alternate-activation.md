# D-2027 Two fixed mana prices for one tap ability

See the [Comprehensive Rules](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [alternative equip prices](d1806-equip-alternatives.md).

- CR 602.2b, 118.9a, 118.9d, 601.2b–h. Select one printed
  payment when announcing the activation, then target and apply
  modifiers to that payment. Both routes use the same activated
  ability and require its source to tap. Its other activation
  conditions and activation limits apply to either payment.
- CR 107.5 and 302.6. Keep the source available to tap and
  observe summoning sickness. Mana from tapping the source cannot
  pay for this activation.
- CR 118.12 and 608.2. Any later payment imposed by the effect
  is offered on resolution to the appropriate player, independently
  of which activation payment was selected.

Tests in `crates/harness/tests/forge_alternate_activation.rs`.
