# D-725 — That player chooses what to keep

Read [CR 608.2c–d and 701.21](d705-survivors.md)
and [the triggering player's identity](d213-event-controller.md).

* A trigger for an opponent's turn remembers the active player.
  When it resolves that player chooses among creatures they control
  then. This includes creatures acquired since the trigger.
* A limit of up to N permits keeping none, including with N or fewer
  candidates. The choice does not target. After the choice, that
  same player sacrifices their other qualifying permanents together.
  No other player's permanents belong to that group.
* The triggered ability is independent of its source once triggered.

Forge ChooseCardEffect uses Defined for the choosing player,
ControlledByPlayer for the pool and MinAmount for the lower bound.
SacrificeAll separately names the same controller.
