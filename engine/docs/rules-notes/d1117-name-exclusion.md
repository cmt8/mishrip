# D-1117 — Exclude a specified name from a card or permanent filter

[Comprehensive Rules, November 6, 2026](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
109.3, 201.1–3, 400.7, 603.10a, 608.2h, 701.23b, 707.2, 709.4,
712.8. See [D-462](d462-named-filters.md) and
[D-746](d746-different-names.md).

* “Not named” is an exclusion of the specified name. Test the object's
  current characteristics including copy effects, changes of name
  and last known information when relevant. An object with no name
  passes this exclusion. A split card outside the stack fails it if
  either half has the specified name. A double-faced card in a library
  has only its front face's characteristics.
* For a search requiring different names, first apply the subtype and
  name qualification. The separate pairwise comparison between chosen
  cards then uses D-746. Keep candidates private, reveal chosen cards,
  and shuffle even if none were found.
* Support one literal exclusion with the same escaping as a positive
  specified name. Reject a repeated name condition and combinations
  with “other” pending review. The latter can treat a renamed source
  differently from the name exclusion alone.

Invented games in `tests/forge_name_exclusion.rs`.
