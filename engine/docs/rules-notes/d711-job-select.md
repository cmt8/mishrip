# D-711 — Job select

Read [CR 702.182a](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [CR 701.3, 301.5](d114-attach.md).

Job select triggers on the Equipment entering. It creates a 1/1
colorless Hero creature token and then attaches the Equipment to
that creature if possible. The ability does not target, and losing
the Equipment before resolution leaves token creation intact.

Forge CardFactoryUtil uses c_1_1_hero, remembers the created tokens
and applies Attach to that group. Use the same treatment of token
replacements and multiple eligible hosts as living weapon.
