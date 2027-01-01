# D-2391. A special action to ignore a library search restriction

- [CR 116.2d, 116.3, 117.3c, 605.3a](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
  and [Double Masters 2022 release notes](https://magic.wizards.com/en/news/feature/double-masters-2022-release-notes-2022-06-24).
  Any affected player with priority can pay to ignore a particular
  permanent's restriction. Give them priority again after payment
  and normal state checks. The action does not go on the stack.
  It can precede resolution of a search spell. There is no priority
  window while the search instruction itself is resolving.
- CR 400.7, 514.2, 611.3. Keep a separate exception per player,
  source object and ability. Once ignored, the effect including
  its payment option is absent for that player through cleanup.
  Control changes leave the source's identity intact. A new object
  must be paid for separately. The payment can cover multiple
  searches of any library that turn.
- CR 101.2, 609.3, 701.23. Ignore only that specific prohibition.
  Payment does not itself allow a search. When still prohibited,
  skip the search and any dependent instructions. An unconditional
  shuffle still happens. The shuffle in an optional search that
  cannot be taken does not happen.
