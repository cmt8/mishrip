# D-2414 — Auras granting abilities to enchanted Equipment

[CR 301.5, 303.4, 604.2, 613.1f, 613.4c, 613.6–8, 702.5a](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [Kaldheim release notes on the Rune cycle](https://magic.wizards.com/en/news/feature/kaldheim-release-notes-2021-01-22).

- An Aura with enchant permanent may target an object that is neither
  a creature nor an Equipment. It still enters and triggers independently
  of the abilities it might later grant.
- Test the enchanted permanent's current types. A creature gets the
  creature benefit directly. Equipment gains a static ability in layer 6
  whose source is that Equipment. Both can apply to the same permanent.
- The Equipment follows its own attachment, even if the Aura, Equipment
  and equipped creature have different controllers. Moving the Equipment
  changes the beneficiary. Removing the Aura ends the grant.
- Recompute the layer walk when the grant starts or ends. A granted
  effect can give a keyword in layer 6 and modify power and toughness in
  layer 7c. A benefit that only modifies stats begins in layer 7c.
