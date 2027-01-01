# D-1044 — Use a supertype as a filter’s first word

[CR 106.7, 205.4, 608.2h, 701.23 and 701.24](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
See [Forge type words](../forge/script-format.md#42-the-type-word)
and [search exclusions](d796-nonlegendary-search.md).

- Legendary and snow apply to many card types. Neither implies a
  creature or a land. A legendary spell trigger checks a spell, and
  a search for a legendary card can find a land. A test of a target
  uses that object at resolution. A count of snow permanents uses
  all matching permanents then controlled by the indicated player.
- A basic land must be a land with the basic supertype. Merely
  having a basic land type or a mana ability is insufficient.
  A reflected color looks at what a qualifying land could produce
  without checking whether its costs are currently payable.
