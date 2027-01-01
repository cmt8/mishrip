# D-593 — Optional mana payment limited by the amount of life gained

[Comprehensive Rules effective November 6, 2026](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
CR 107.3f, 118.3, 118.5, 118.12, 119.9,
[CR 603.2, 603.3](603-triggered-abilities.md),
[CR 608.2c–d, 608.2g](608-resolution.md)
and [CR 605.3a](601-casting-602-activating-605-mana.md).

- Use the amount actually gained in one event after all
  replacements. A separate gain creates a separate trigger.
  Later life loss and the source leaving the battlefield do
  not change the amount that was gained.
- The ability's controller may decline as it resolves. A player
  who chooses to pay chooses X at that time. Offer only values
  the player can pay, up to the amount gained. Choosing zero is
  allowed. Paying zero still requires a choice.
- Use the regular payment procedure, including legal mana
  abilities and spending restrictions. After payment, draw that
  many cards one at a time with ordinary draw replacements.

Invented games in `tests/forge_life_gain_payment.rs`.
