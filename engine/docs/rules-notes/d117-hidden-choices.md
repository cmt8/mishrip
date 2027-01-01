# D-117: choosing from another player's hidden zone, and random picks (rules read 2026-11-21, CR effective 2026-11-06)

## Hidden zones and who may see them
- **400.2** Public zones are zones in which all players can see the cards' faces, except for
  those cards that some rule or effect specifically allow to be face down. Graveyard,
  battlefield, stack, exile, ante, and command are public zones. Hidden zones are zones in
  which not all players can be expected to see the cards' faces. Library and hand are hidden
  zones, even if all the cards in one such zone happen to be revealed.
- **402.3** A player may arrange their hand in any convenient fashion and look at it at any
  time. A player can't look at the cards in another player's hand but may count those cards
  at any time.
  -> a hand card that was shown and is no longer revealed can't be followed by anyone else: the
  owner may rearrange the hand. Once the reveal ends, the card is hidden again
  (`Event::NoLongerRevealed`), so a later move out of the hand doesn't say which it was.
- **401.2** Each library must be kept in a single face-down pile. Players can't look at or
  change the order of cards in a library.

## Reveal and look
- **701.20a** To reveal a card, show that card to all players for a brief time. If an effect
  causes a card to be revealed, it remains revealed for as long as necessary to complete the
  parts of the effect that card is relevant to. [...]
- **701.20b** Revealing a card doesn't cause it to leave the zone it's in.
- **701.20d** If cards in a player's library are shuffled or otherwise reordered, any revealed
  cards that are reordered stop being revealed and become new objects.
- **701.20e** Some effects instruct a player to look at one or more cards. Looking at a card
  follows the same rules as revealing a card, except that the card is shown only to the
  specified player.
  -> "target player reveals their hand": every card of it (those the choice may not take too)
  is shown to every player (`Event::Revealed`), for the part of the effect that chooses and
  discards or moves; then the cards still in the hand stop being revealed. "Look at target
  player's hand": the same, shown only to the player who looks (`Event::LookedAt`); every
  other seat learns how many cards, not which.

## Discard
- **701.9a** To discard a card, move it from its owner's hand to that player's graveyard.
- **701.9b** By default, effects that cause a player to discard a card allow the affected
  player to choose which card to discard. Some effects, however, require a random discard or
  allow another player to choose which card is discarded.
  -> `Effect::Discard::by`: the owner (default), another player ("you choose a nonland card
  from it. That player discards that card"), or nobody (at random). A card chosen by another
  player is still discarded by its owner: the move is a discard (`MoveCause::Discard`), into
  the owner's graveyard.

## Search
- **701.23a** To search for a card in a zone, look at all cards in that zone (even if it's a
  hidden zone) and find a card that matches the given description.
- **701.23b** If a player is searching a hidden zone for cards with a stated quality, such as
  a card with a certain card type or color, that player isn't required to find some or all of
  those cards even if they're present in that zone.
- **701.23d** If a player is searching a hidden zone simply for a quantity of cards, such as
  "a card" or "three cards," that player must find that many cards (or as many as possible,
  if the zone doesn't contain enough cards).
- **701.23e** If the effect that contains the search instruction doesn't also contain
  instructions to reveal the found card(s), then they're not revealed.
- **701.24a** To shuffle a library or a face-down pile of cards, randomize the cards within it
  so that no player knows their order.
  -> "search target player's library for a card and exile it. Then that player shuffles": the
  searcher looks at every card of that library (`PlayerView::revealed` while choosing), knows
  what it found (`Event::SearchFound`); the owner shuffles, which ends what the searcher knows
  of the library (701.20d, `Event::Shuffled`).
- Choosing from a hand that is revealed or looked at is not a search: 701.23b doesn't apply.
  "You choose a nonland card from it" must choose one if there is one (608.2d: a player can't
  choose an option that's illegal or impossible, and nothing says "may"); with none, nothing is
  chosen, and the hand was still revealed.

## Order of choices and actions
- **101.4** If multiple players would make choices and/or take actions at the same time, the
  active player makes any choices required, then the next player in turn order [...] Then the
  actions happen simultaneously. **101.4a** If an effect has each player choose a card in a
  hidden zone, such as their hand or library, those cards may remain face down as they're
  chosen. However, each player must clearly indicate which face-down card they are choosing.
  **101.4b** A player knows the choices made by the previous players when making their choice,
  except as specified in 101.4a.
- **608.2c** The controller of the spell or ability follows its instructions in the order
  written. [...]
- **608.2d** If an effect of a spell or ability offers any choices other than choices already
  made as part of casting the spell, activating the ability, or otherwise putting the spell or
  ability on the stack, the player announces these while applying the effect. The player can't
  choose an option that's illegal or impossible [...]
- **608.2e** Some spells and abilities have multiple steps or actions, denoted by separate
  sentences or clauses, that involve multiple players. In these cases, the choices for the
  first action are made in APNAP order, and then the first action is processed
  simultaneously. [...]
  -> "each player discards three cards at random": every player's cards are picked (APNAP),
  then all are discarded at once.

## Random
- The CR has no rule of its own for "at random" beyond 701.9b and the randomizations it names
  (701.24a shuffling, 705 coin flips): each card the effect could take is equally likely. The
  engine's only randomness is `GameState::rng` (invariant 1), drawn by `GameAction::Random`
  over the eligible cards in the order of their zone; nobody looks and nothing is revealed
  before the pick (the picked card becomes public by arriving in a public zone, 400.2).
