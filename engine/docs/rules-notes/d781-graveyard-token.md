# D-781 — Token copies of permanent cards in graveyards

[CR 400.7, 608.2b, 707.2, 707.8a and 707.9](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[grants to created tokens](d426-token-keyword-grants.md) and
[delayed actions](d737-copy-group.md).

* A graveyard is public. Choose a legal permanent card in that zone
  and check the same object again when the ability resolves. If it
  left, even a later return is a new object. Otherwise the card
  remains where it is and the token enters under its creator's control.
* A token copying a double-faced card outside the battlefield has
  both faces. Apply copy exceptions such as gaining a card type as
  part of the copiable values. An independent grant of haste is
  excluded from those values.
* Forge CopyPermanentEffect.getDefinedCardsOrTargeted uses the
  targets selected with TgtZone and ValidTgts. Keep the delayed
  action scoped to the created tokens, including extra copies
  made by replacements.
