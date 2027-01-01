# D-1821 Resolve mana and draw instructions on the stack

[Comprehensive Rules](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt) 605.1a as of 2026-11-06 excludes an activation whose cost or effect moves cards to or from a library. Ignore other replacement effects for classification. Drawing even one card meets that test (121.1). The activation therefore cannot supply mana mid-payment (605.3a). CR 121.8 does not apply to this activation in a payment, since the activation cannot occur there.

Under 602.2, 608.2c–d and 701.6a, pay costs on activation, allow responses, and choose any required mana color only on resolution. The normal draw pipeline then applies replacements and prohibitions. Countering the ability leaves costs paid while stopping both instructions. The compiler recognizes a direct, mandatory draw for the controller. Conditional, optional, zero and incomplete draw links remain blocked. The independent catalog check requires an unconditional trailing draw in the effect sequence.

The invented scripts in `forge_draw_for_mana` exercise the distinction at priority and when offering payments, the priority window for responses, hidden draw events, save and restore at the mana choice, and two-color production under replaced or prohibited draws.
