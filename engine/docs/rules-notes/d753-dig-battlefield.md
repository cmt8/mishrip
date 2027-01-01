# D-753 Putting eligible cards onto the battlefield after a look

- CR 401.2, 401.4, 608.2c and 701.20. Looking is private.
  Revealing shows the specified cards to all players.
  When choosing up to one card privately, a decision without
  any qualifying card must look the same to other players as
  a decision that could pick one.
- CR 110.2a, 202.3, 205.3 and 603.6a. Check each card's
  characteristics as a card in the library. Multiple cards
  chosen by a single instruction enter together. Entering by
  this effect is not casting a spell.
- The rest go to the bottom in random order when specified.
  Forge DigEffect defaults both LibraryPosition fields to -1
  and uses each only for its corresponding library destination.
  An explicit first -1 is still the default when that
  destination is the battlefield. See docs/forge/effects.md §16.
