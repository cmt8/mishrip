# D-193. Winning or losing by instruction

[Comprehensive Rules (2026-11-06)](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
lines 295–326. See also [resolving effects](608-resolution.md),
[leaving the game](800.4-leaving-the-game.md),
[delayed triggers](603-delayed.md) and [state-based actions](704-sba.md).

* **104.1, 104.2a–b, 104.3h.** A win by effect ends the game at
  once. This includes free-for-all multiplayer with unlimited range
  of influence. Do not emit losses for the other players. Limited
  range of influence and team variants are outside the game modes.
* **104.3e, 104.4a.** A loss by instruction happens immediately on
  resolution. Apply losses in one instruction as a single batch.
  If everyone still playing loses this way, the game is a draw.
  If only one remains, that player wins immediately.
* **608.2a–c, 608.2m.** Check intervening conditions and targets
  at resolution. Evaluate a life-total qualification at the relevant
  instruction. If play continues, carry out subsequent instructions
  even if the resolving spell or ability has left the stack.
* **800.4a, 800.4j.** In multiplayer, each loser leaves immediately
  during resolution. The active player's departure does not end
  the turn.
* **603.7, 608.2c.** An ability delayed until the next upkeep can be
  countered. If it resolves and asks a player to pay to avoid losing,
  the player pays at that time.

Forge evidence in docs/forge/effects.md (LosesGame and WinsGame).
Game-ending instructions consume their normal resolution conditions,
target legality and player references. The special turn-specific
end-step loss from [D-189](d189-extra-turns.md) uses the same effect.

Invented gameplay examples and refusal tests in forge_game_end.rs.

The same Rules text at lines 794–798 and 833 distinguishes a
mandatory cost from a choice (**118.3a, c, 118.12**). Wording
"pay … If you don't …" requires paying when sufficient usable
mana is in the pool. A player may decline to activate mana abilities.
For this delayed loss, distinguish the stated mandatory cost from
Forge's usual optional payment for an UnlessCost.
