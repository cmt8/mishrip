# D-704 — Keeping a creature with a vow counter

See [CR 101.4, 122.1, 400.7, 508.1c, 611.2b, 701.21](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [2021 rulings on Promise of Loyalty](https://mtg.wtf/card/c21/21/Promise-of-Loyalty).

* Each player with a creature chooses one, in APNAP order.
  The permanent is chosen without targeting. Each player places
  their own counter and sacrifices their other creatures.
* The restriction from the resolving spell keeps the identity
  of that creature and that spell's controller. Changing control
  of the creature does not remove the restriction. The creature
  may still attack other players and their planeswalkers.
* A vow counter has no intrinsic rules. The restriction expires
  when the last vow counter leaves. Returning a vow counter later
  does not restore it. Moving the counter does not transfer it.

Forge RepeatEach supplies the chooser and placer. Effect remembers
the choices and ends the CantAttack for each one on ForgetCounter.
