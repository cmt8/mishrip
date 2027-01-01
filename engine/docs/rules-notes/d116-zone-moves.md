# D-116: zone moves (rules read 2026-11-21, CR effective 2026-11-06)

- **122.6** Some spells and abilities refer to counters being put on an object. This refers to
  putting counters on that object while it's on the battlefield and also to an object that's
  given counters as it enters the battlefield. **122.6a** If an object enters the battlefield
  with counters on it, the effect causing the object to be given counters may specify which
  player puts those counters on it. If it doesn't, the object's controller does.
  -> "return it to the battlefield with a +1/+1 counter on it" is part of the move
  (`Proposed::Move::counters`); doublers see it; no counter is put on a permanent already there.
- **614.1c** "[This permanent] enters with ..." effects are replacement effects.
- **712.11a** If a spell or ability puts a double-faced card onto the battlefield
  "transformed" or "converted", it enters with its back face up. If a player is instructed to
  put a card that isn't a double-faced card onto the battlefield transformed, that card stays
  in its current zone. **712.11b** (an instant or sorcery back face): it stays too.
  **701.27j** is the same for a spell. -> `Effect::PutInto::transformed`; the engine moves
  only cards with a permanent back face.
- **401.4** Two or more cards put in a specific position of a library at once: the owner
  arranges them; the order isn't revealed. **401.7** "Nth from the top" in a library with fewer
  than N cards: the bottom. -> `LibraryPosition::Beneath(n)` (Forge's zero-indexed
  `LibraryPosition$ n`, n cards above).
- **603.3a / 109.4** An ability's controller is who controlled its source when it triggered;
  for a trigger about its own source "the graveyard of the triggering card's controller" is
  "your graveyard".
- **608.2d** An instruction telling a player to choose makes that player choose: "target
  opponent exiles a card from their hand" is the opponent's choice, from their own hand.
