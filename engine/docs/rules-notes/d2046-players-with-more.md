# D-2046 Search limit based on other players' permanents

See [CR 109.5, 608.2h, 701.23a–b, 701.24 and 800.4](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

- Take the count once when applying the instruction. Compare current
  controllers and current types of permanents, counting each player
  still in the game once if their count exceeds yours by at least
  the indicated difference. Changes while a trigger waits matter.
- An effect that grants a search for up to that many cards with
  a specified quality allows the controller to find fewer, including
  none. Reveal cards going to hand as required. A subsequent shuffle
  still happens even if no cards are found.
- The pinned Forge `PlayerProperty.withAtLeast` code reads one
  digit, a card type and the comparison player. Check these fields
  before lowering the count.

Tests in `crates/harness/tests/forge_players_with_more.rs`.
