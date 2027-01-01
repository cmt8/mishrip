# D-1566 Read a moved card's characteristics in a later instruction

CR 400.7j, 608.2c, 608.2h (2026-11-06). A later instruction following a
move from a graveyard to a hand uses the card's last known characteristics
in the public zone. Its destination does not become publicly inspectable.
CR 107.1b floors negative amounts of life lost at zero.

CR 603.4, 608.2a–b. A trigger's intervening condition applies at triggering
and on resolution. If the condition holds and the target is still legal,
make the move. Test the separate condition for the life change when that
instruction is reached. Missing memory and unrecognized quantities continue
to block translation.
