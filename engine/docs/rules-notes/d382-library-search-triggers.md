# D-382 — Searching one's own library

Comprehensive Rules, November 6, 2026.
[CR 701.23a–b, 701.23d–e, 701.23i](701-search-scry-surveil-library.md),
[CR 603.2, 603.3, 603.10](603-triggered-abilities.md),
[search choices](d332-search-zones.md) and
[Forge SearchedLibrary](../forge/triggers-statics-replacements-keywords.md).

- One search happens when the player actually searches a library.
  Finding zero cards counts, even with a possible match. Searching
  for more than one card remains a single search.
- Only a player searching **their own** library meets this
  condition. Other players searching that library, or the player
  searching another player's library, do not. Shuffling alone and
  later selections among previously found cards are not searches.
- An optional search declined before looking supplies no event.
  If the player chooses zones, the library must be among the zones
  searched. Subsequent choice of a card from a different zone
  does not undo a library search.
- Trigger once at the performed event. Only abilities already
  watching it qualify. Put pending triggers on the stack after
  resolution, before the next priority. The public event supplies
  the searcher's identity and no card information.

Invented scripts in `tests/forge_library_search_triggers.rs`.
