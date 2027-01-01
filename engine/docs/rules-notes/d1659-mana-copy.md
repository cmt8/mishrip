# D-1659. A delayed copy for each mana spent

See [CR 106.6a, 603.7e, 605.3b, 608.2h and 707.10](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
(effective 2026-11-06) and the [Modern Horizons 3 release notes](https://magic.wizards.com/en/news/feature/modern-horizons-3-release-notes).

- Each unit carries its own delayed trigger, including additional units
  from a replacement effect. Keep the source of the mana ability and
  distinguish those units from interchangeable plain mana.
- The spell or activated ability paid for is the object on the stack.
  An activated ability's source permanent is a different object.
  An unrelated payment during resolution is neither casting a spell
  nor activating an ability.
- If the original was countered before the trigger resolved, copy it
  using its last known information. Retain announced choices and allow
  new legal targets. The copy itself was neither cast nor activated.
- An activated mana ability resolves immediately without becoming a
  stack object. Its payment can fire the delayed trigger, but there is
  no stack object to copy.
