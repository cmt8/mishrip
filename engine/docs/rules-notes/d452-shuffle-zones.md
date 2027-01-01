# D-452 — Shuffle a hand and graveyard into one library

Comprehensive Rules effective November 6, 2026.
[CR 400.3, 401.4](d082-top1000.md),
[CR 400.7, 608.2c](608.2c-400.7j-those-cards.md),
[CR 701.24a, 701.24c–d](701-search-scry-surveil-library.md),
[CR 101.4](117-priority-101.4-apnap.md),
[CR 903.9b](903-commander.md) and
[Forge ChangeZoneAll](../forge/effects.md#20-changezoneall--572-cards-676-lines--changezonealleffect).

- Identify the affected players and both zones when the
  instruction resolves. Each player's cards go only to
  that player's library. “Your” refers to the controller
  of the spell or ability. “Each player” includes opponents.
- Move the cards together. This is neither discarding nor
  searching. Apply zone-change replacements, including an
  owner's choice to send a commander to the command zone.
- Shuffle each affected library once even if neither zone
  contained any cards or all moves were replaced. Never
  expose the order of a hidden library. Finish all shuffles
  before continuing with draws or another instruction.

- A direct spell must start with the shuffle. Exiling
  the resolving spell before the shuffle is different
  from changing its destination as it leaves the stack
  after resolution. Reject this earlier move (CR 608.2c).

Invented games in `tests/forge_shuffle_zones.rs`.
