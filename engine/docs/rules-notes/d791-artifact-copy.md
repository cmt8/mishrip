# D-791 — Copies with artifact as the only card type

See [CR 707.2–5, 707.9a–d](707-copies.md),
[CR 205.1a, 208.3, 302.6, 305.6, 306.5, 715.3a](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and the [Machine God's Effigy notes](https://magic.wizards.com/en/news/feature/the-brothers-war-release-notes).

* The exception sets artifact as the only card type. Keep
  supertypes and artifact subtypes, remove unrelated subtypes
  and the abilities intrinsic to other types. Leave printed
  abilities, including activated and triggered abilities, intact.
  Printed power and toughness matter if the artifact later
  becomes a creature. A noncreature on the battlefield has neither.
* A mana ability supplied by the copy effect is itself copiable.
  The card's own printed ability still works if the player declines
  to copy. The tap-symbol restriction for creatures does not apply
  to a noncreature artifact on its first turn.
* Forge CardFactory removes the card types before adding the
  specified types. Accept the explicit remove flag together with
  the single artifact type and apply the correlated subtype rule.
