# D-1110 — Restrict searches caused by the searcher’s own spells and abilities

[Comprehensive Rules, November 6, 2026](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
101.2, 109.5, 608.2b–d, 609.3, 701.23–24, 724.2.
[War of the Spark release notes](https://magic.wizards.com/en/news/feature/war-spark-release-notes-2019-04-19)
for Ashiok. See [D-332](d332-search-zones.md) and
[D-481](d481-controlled-search.md).

* Evaluate the restriction as the search would occur. It applies if
  the affected opponent is the controller of the resolving object,
  the searcher and the owner of the library. A separate player
  controlling a search does not change the searcher's identity.
  Searching a different player's library and searches caused by
  another player's spell or ability remain possible.
* A prohibited search gives no information and does not trigger search
  abilities. An optional search cannot be chosen. Skip its dependent
  shuffle. A mandatory instruction to shuffle still happens even when
  an earlier search is impossible. A search across several zones may
  still include any permitted zone. A conditional library shuffle
  requires an actual library search.
* If the only target of a mill instruction becomes illegal the entire
  ability fails to resolve. Otherwise finish milling that player,
  then exile the cards in all opponents' graveyards together. This
  includes newly milled cards for an opponent. There is no opportunity
  to act between these instructions.

Invented games in `tests/forge_prohibit_own_search.rs`.
