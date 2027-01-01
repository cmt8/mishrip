# D-790 — Exile and return a copy at its controller's upkeep

See [CR 707.2, 707.5 and 707.9a](707-copies.md) and
[CR 110.2a, 111.8, 113.7a, 400.7j, 603.3a, 608.2d](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

* The granted upkeep ability belongs to the copy. Its controller
  decides whether to exile that permanent on resolution. Losing
  the ability after it triggers does not counter it, but the
  original object must still be present to be exiled.
* The same effect can find the new card in exile. It cannot bring
  back an object that failed to reach exile or a token that left
  the battlefield. The entering card is a new permanent, with its
  original replacement abilities available for the new entry.
* Forge AbilityUtils uses CorrectedSelf to find the changed card.
  ChangeZoneEffect treats GainControl True as return under the
  activator's control. The copy grant here explicitly gives the
  card to its owner in Oracle. Require that wording for the
  owner-controlled instruction, even in the presence of this flag.
