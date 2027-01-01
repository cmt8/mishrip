# D-607 — Opposing lands entering without being played

Comprehensive Rules effective November 6, 2026.
[CR 305.1–4, 603.6a](d381-land-play-triggers.md),
[CR 603.2c,h, 603.5](d346-once-per-turn-action.md),
[CR 701.23, 701.24](d332-search-zones.md).

- A land played by special action or played during resolution
  does not qualify. A land put on the battlefield by an effect
  or created as a token can qualify. Check its controller and
  type on entry. Playing a land from outside the hand is still
  playing it.
- Match the land-play cause to the new object, then collect
  qualifying entries in the same event. Multiple lands put
  onto the battlefield together can cause just one trigger.
- On accepting the optional search, consume the action for this
  turn even if no card is found. Declining or countering the
  trigger does not consume it. An earlier instance still on
  the stack cannot authorize a second search after acceptance.
- Search only the specified player's library. A search naming
  a quality can fail to find. Shuffle after searching, including
  a search with no result.

Invented games in `tests/forge_unplayed_lands.rs`.
