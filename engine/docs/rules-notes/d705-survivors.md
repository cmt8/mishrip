# D-705 — Choosing which permanents to keep

Read with [CR 101.4](117-priority-101.4-apnap.md),
[CR 608.2](608-resolution.md), [CR 611.2](611.2-lasting-effects-615-prevention.md),
[CR 701.21](d176-sacrifice.md), [the Single Combat rulings](https://magic.wizards.com/en/news/feature/war-spark-release-notes-2019-04-19)
and [the Mount Doom release notes](https://magic.wizards.com/en/news/feature/the-lord-of-the-rings-tales-of-middle-earth-release-notes).

* On resolution choose among the specified objects. This does not
  target. Up to N can be zero. A mandatory N includes all available
  objects when fewer than N are eligible.
* When each player chooses, use APNAP order and disclose earlier
  choices. A combined choice of several types takes objects from
  the union. A creature planeswalker is only one candidate.
* After all choices, move the unchosen permanents in one batch.
  A sacrifice includes indestructible objects. Destroying uses the
  ordinary destruction checks. A following effect uses the resulting
  game state, including if no objects were removed.
* A prohibition lasting through the end of your next turn starts
  immediately. In multiplayer, if its controller leaves before then,
  it ends as that player's next turn would have begun (CR 800.4m).

Forge ChooseCardEffect chooses the survivors. SacrificeAll, DestroyAll
or ChangeZoneAll excludes chosen objects. A separate follow-up can
create a temporary casting restriction or deal damage.

For a return to hand, count larger opposing hands only as the
following draw resolves. Cards returned to their owners count now,
including the controller's returns. A tie does not qualify. The same
dynamic count works for investigate (CR 608.2h, 701.16).
