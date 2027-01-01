# D-148 — Optional draws on resolution

[Comprehensive Rules effective 2026-11-06](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
See [118.12 and 608.2d](608.2h-its-controller-that-player.md)
and [121.2, 608.2h and 701.9a](d113-each-player-draws.md).

* CR 118.12 and 603.5. The controller chooses on resolution whether to
  draw. The decision to draw commits them to the following instruction,
  even if a replacement changes the draw or the number is zero. There is
  no second decision about whether to discard.
* CR 121.2–4, 608.2c–d. Perform the individual draws in order before
  continuing. An empty library does not preclude choosing to draw. The
  deferred state-based check occurs after resolution. An explicit ban on
  drawing would preclude choosing that action. Cards imposing draw bans
  and per-turn draw limits remain unsupported.
* CR 608.2h. A shared X is evaluated once as this instruction is reached.
  The discard is from the hand after the draws and replacement effects.

Forge encodes the choice as a triggered `AB` with `Cost$ Draw<N/You>`,
sometimes redundantly with `OptionalDecider$ You`, or as a switched
`UnlessCost` paid by the controller on a single instruction. These are
resolution choices. They cannot be used as an activation or casting cost.
