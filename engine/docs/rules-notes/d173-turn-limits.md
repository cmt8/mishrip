# Turn restrictions (D-173)

[Forge flags](../forge/script-format.md) occur at several different
points in a game. Keep those checks separate.

- [602.5b–d](601-casting-602-activating-605-mana.md). A restriction to
  your turn allows responding to another spell. Check the player who
  would activate the ability and still check any other restrictions,
  including the activation count for this object.
- [603.2c, 603.3a, 603.10a](603-triggered-abilities.md). A turn
  restriction on an event applies when detecting it. Use the trigger
  source's controller, including last known information for departures.
  A second event of the same ability can be unrestricted. Keep these
  checks separate from intervening conditions (603.4).
- [608.2c](608-resolution.md). A turn condition on one instruction
  determines whether to perform that instruction. Carry on with later
  instructions regardless.
- [614.12, 615.1](614-616-replacement-prevention.md). A permanent can
  enter tapped depending on whose turn it is. Use the controller it
  would have on entry. Damage prevention checks the turn as the damage
  would occur, relative to the prevention ability's controller.
- [800.4j](800.4-leaving-the-game.md). If the active player leaves the
  game, that turn finishes without an active player. Surviving players
  can still satisfy a condition that it isn't their turn. A condition
  requiring an active opponent fails.
- [602.2a and 701.20a, November 6, 2026](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
  A source that remains in hand needs a public reveal lasting until its
  ability leaves the stack. Block that activation until the client can
  track and end such a reveal.

Invented multiplayer games in `crates/harness/tests/forge_turn_limits.rs`.
