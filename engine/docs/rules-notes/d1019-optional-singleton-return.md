# D-1019 — Keep an optional return separate from an optional target

CR 603.3d, 601.2c and 115.6 allow the controller to announce zero
targets when a triggered ability says up to one target. With none, no
target check prevents an independent instruction from taking effect.
If a target was chosen and all targets become illegal, the entire ability
fails to resolve under CR 608.2b, including the independent instruction.

CR 603.5 and 608.2c–d defer the choice on a may clause to its point in
resolution. Choosing a target does not commit the controller to returning
that card. A missing or illegal target cannot be returned, so no decision
is necessary in that case. Limit this extension to a normal singleton
group. Multiple cards would need independent decisions and one batch
of moves.
