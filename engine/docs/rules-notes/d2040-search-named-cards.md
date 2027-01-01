# D-2040 Search an opponent's zones for a chosen name

See [CR 201.3–4, 601.2c, 603.3d, 608.2b–d, 701.23a–g and 701.24a](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[choosing a card name](d743-choose-card-name.md) and
[private information](400-hidden-information.md).

- Put the opponent target on the spell or trigger. The controller
  publicly chooses a name only as it resolves, after confirming the
  target is legal and before looking at any hidden cards.
- Use the catalog for names, independently of deck contents.
  Interchangeable names refer to the same card. Split cards can
  match either name and double-faced cards use the front in all
  three zones.
- Search that opponent's graveyard, hand and library together.
  The searching player sees all qualifying and nonqualifying cards
  in those zones, subject to limits on library searches. No other
  player gains that access. Treat an empty result like any other
  search until the choice is made.
- Exile up to the stated number of matches in total. Finding none
  is legal even with a match in the public graveyard. The opponent
  shuffles their library afterwards, including on a miss.

Tests in `crates/harness/tests/forge_search_named_cards.rs`.
