# D-2039 Moving a targeted face-up exiled card

See [CR 111.8, 400.7, 406.3, 608.2b and 701.24a–c](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

- Exile is shared. A face-up card owned by any player is a possible
  target, including one exiled by another ability. A face-down card
  remains face down even if a player has permission to look at it.
  Tokens are not cards.
- Recheck the targeted exiled object on resolution. If it is no
  longer legal and it was the sole target, none of the instructions
  resolve. A card that leaves exile and returns is a new object.
- Use the owner's graveyard or library. A shuffle instruction on
  a resolving ability still randomizes that library even if a
  replacement prevents the intended move.

Tests in `crates/harness/tests/forge_target_face_up_exiled.rs`.
