# D-590 — A single entry event after exile and a library search

Comprehensive Rules effective November 6, 2026.
[CR 603.3d, 608.2b–c](608-resolution.md),
[CR 400.7, 608.2f, 603.6a](d112-zone-change-triggers.md),
[CR 701.23, 701.24](701-search-scry-surveil-library.md)
and [CR 111.8, 704.5d](d149-temporary-exile.md).

- Up to one target permits choosing no creature. A trigger with
  no chosen target still resolves. If the chosen target became
  illegal before resolution, there are no legal targets and no
  search or shuffle follows.
- Exile the target first. When searching for one card with a
  stated quality, the player can find no card. The search and
  the final shuffle still happen. Leave a found card in its
  library until the instruction that moves it.
- Put the exiled card and any found card onto the battlefield
  together under the controller of the ability. Neither depends
  on finding the other. A token that left cannot return.
- Any search result remains private until the card moves to a
  public zone. Do not emit a reveal or an early shuffle.

Invented games in `tests/forge_exile_and_search.rs`.
