# D-438 — Draw limits

Rules effective November 6, 2026. See
[CR 121.2–6 and 614.17](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

* CR 121.1–2. Each draw is a separate event. A mandatory draw
  instruction does what it can. Use the cards actually drawn by
  that player during the current turn, including earlier draws
  before the restriction began. Each player draws in turn order.
* CR 121.2b, 121.3. An optional draw of a stated amount requires
  the full allowance. A choice of up to that many can select
  only an allowed amount. The affected player may differ from
  the chooser. An empty library alone does not bar choosing a draw.
* CR 121.4–6, 614.17. A prohibited draw is not attempted. It
  cannot be replaced by dredge or an ordinary draw replacement.
  If a permitted draw is replaced, that card was not drawn.
  Looking at cards and putting one directly into hand is not a draw.

Forge StaticAbilityCantDraw.java takes the strictest remaining
limit for each player. DigEffect.java uses ChangeValidDesc for
the prompt. The actual filter is still supplied by ChangeValid.
