# D-514 — Splicing text onto a spell

[CR 118.8, 601.2b–h, 608.2b–c, 612.10, 701.20, 702.47,
707.10](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
(November 6, 2026) and the
[Modern Horizons Release Notes](https://magic.wizards.com/en/news/feature/modern-horizons-release-notes-2019-05-31).

- Splice is a static ability of a card in hand. Announce a
  set of different cards to splice onto a qualifying spell.
  Reveal those cards together and choose an order for the
  added text. Each card stays in hand and stays revealed
  through the spell's time on the stack unless it moves.
- Combine all additional mana costs with the announced cost
  before applying reductions. Free casting still requires
  payment of additional costs. Do not change mana value,
  colors, subtypes or source.
- Choose targets for any added text during casting, after
  choosing the splices. Targeted splice text requires the
  normal legality and payment checks and stays outside
  this first implementation.
- After checking the spell's targets, resolve its own text
  before any added text. If every target is illegal the
  spell does not resolve at all. A copy of the spell keeps
  its splice choices and order without a new casting or
  new payments. No other zone keeps the added text.
