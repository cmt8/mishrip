# D-1552 Explicit transformed casting after a Siege is defeated

See [Siege defense](d676-siege-defense.md) and
[converted casting](d1387-cast-converted.md).

- CR 310.12b, 712.8. Defeat authorizes the back face of the actual
  transforming card exiled this way. The normal list of castable faces
  cannot supply this permission.
- CR 118.9, 601.3, 608.2g. Paying no mana cost does not authorize a
  different face by itself. Another alternative cost cannot be combined
  with that offer. Test prohibitions against the proposed back-face
  spell, keeping legal targets and additional payments mandatory.

Tests in `forge_siege.rs`, `forge_cast_converted.rs` and `forge_disturb.rs`.
