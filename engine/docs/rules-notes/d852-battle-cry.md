# D-852 Grant battle cry as a separate attack trigger

See [CR 508.1–4](d107-enters-attacking.md),
[CR 603.3](603-triggered-abilities.md),
[CR 611.2c](611.2-lasting-effects-615-prevention.md)
and [CR 702.91](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

* Battle cry is a triggered ability. Every instance on an
  attacker triggers independently upon declaration.
* As each trigger resolves, give each other attacking creature
  +1/+0 until end of turn. Include attackers assigned to other
  players and planeswalkers. If the source has since left,
  the trigger still resolves.
* A creature that entered attacking before the trigger
  resolved gets the bonus. One that enters afterward does
  not. Entering attacking never triggers battle cry itself.
  Effects from multiple instances accumulate until cleanup.

Forge CardFactoryUtil builds an attack trigger with PumpAll
for other attacking creatures. Its AddKeyword and Pump forms
grant the same ability.
