# D-595 — Land cards put into your graveyard from your library

Comprehensive Rules effective November 6, 2026.
[CR 603.2c, 603.2g, 603.6, 603.10, 608.2f](d112-zone-change-triggers.md),
[CR 400.7, 701.17](d375-milled-return.md).

- A single event moving several qualifying cards to a graveyard
  gives one trigger for one or more of them. Record only the
  cards actually put there from the specified library. This
  includes moves other than milling. Cards sent to exile instead,
  earlier arrivals and other players' cards are excluded.
- Find these cards by their identities upon arrival in the
  graveyard. A card that moved again, even back to this same
  graveyard, is a different object. No target is designated.
- On resolution, put all cards still there onto the battlefield
  tapped in one event with normal entry replacements. Another
  qualifying event has its own group, even if both triggers are
  on the stack at once.

Invented games in `tests/forge_triggered_land_cards.rs`.
