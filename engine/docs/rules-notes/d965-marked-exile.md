# D-965. Play another player's cards with counters in exile

[CR 118.14, 122.2, 305.2–3, 400.7, 400.7k, 406.3, 601.3,
611.3, 701.9a](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
(effective 2026-11-06). See [D-961](d961-linked-discard.md).

- One discard trigger follows one card to the graveyard, including
  the madness exception. A replacement that sent it elsewhere or
  a later move can leave nothing there. Exile only the identified
  object and put the specified counters on it as part of that move.
- The static ability cares about the current counter count,
  ownership and zone. It can apply to a card exiled by a different
  ability. It ends when the source leaves or loses the ability.
  Ordinary zone changes clear the counters.
- During the controller's turn the permission allows normal land
  plays and casts, including alternative spell faces. The turn
  condition grants neither extra land plays nor flash. Any-type
  mana applies when casting that way, including paying a colorless
  requirement. Check the permission before moving to the stack.
