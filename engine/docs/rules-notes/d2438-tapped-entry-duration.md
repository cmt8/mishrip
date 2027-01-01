# D-2438 — Separate untap and entry durations

[CR 400.7, 500.4, 502.3, 608.2c, 611.2a, 614.1c–d, 614.12,
701.26a, 706.3, 800.4m](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [Cone of Cold](https://mtg.wtf/card/clb/61/Cone-of-Cold).

- Resolve just the die result's matching row. The group to be tapped
  includes creatures already tapped. A reference to those creatures
  keeps the original group even though tapping some is impossible.
- The instruction to stay tapped applies during the next untap step
  of each affected object's controller. It permits other untap effects.
- A separate replacement until the spell controller's next turn
  checks new entrants as they would exist on the battlefield. Those
  entrants enter tapped. They do not join the earlier group, so they
  untap normally. The entry replacement expires as the spell
  controller's next turn begins.
