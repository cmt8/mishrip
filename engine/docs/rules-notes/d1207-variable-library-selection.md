# D-1207. Variable numbers of cards chosen from a library

[CR 107.3, 401.4, 608.2c–d, 608.2h, 609.3, 701.20,
702.33a and 707.10](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
(effective 2026-11-06).

- Measure the number of cards to look at and the number to take
  when resolving the instruction. Casting decisions such as X or
  kicker stay with a spell copy. Battlefield and graveyard counts
  use the current game state.
- Counting two separate presence conditions gives at most one
  for each. Two cards that both match only one condition satisfy
  just that one. A single card can satisfy both conditions.
- A mandatory number takes as many eligible cards as possible
  when there are fewer. A maximum permits choosing none. With a
  private look, only the instructed player sees the candidates.
  Reveal cards only as instructed or when they become public.
- Put the rest in the indicated zone. A random order removes the
  player's ordering choice. Continue to later instructions even
  if the library was empty.
