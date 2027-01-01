# D-354 — Choosing the quality of protection

[Comprehensive Rules effective 2026-11-06](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[702.16](d108-protection.md), [608.2b–d](608-resolution.md).
Paraphrases follow.

* CR 105.1, 105.2c and 702.16a. The five colors are distinct from
  colorless. Offer colorless only when expressly allowed. The chosen
  quality applies to the source checked for targeting, damage,
  attachment and blocking.
* CR 205.2a–b. All fifteen card types are legal choices, including
  nontraditional types. Choosing one covers a source with that type
  even when the source has additional types. A supertype or subtype
  cannot be chosen as a card type.
* CR 608.2b–d. Choose targets at announcement and check their
  legality on resolution. The controller chooses one quality then,
  before applying a temporary keyword to the legal recipient.

Forge ProtectEffect.java expands AnyColor and allows a further choice
of colorless. It expands CardType using CardType.java. Use CR 205.2a
for that list. The source's internal Stickers entry does not appear
in the rules list.
