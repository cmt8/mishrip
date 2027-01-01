# D-351 — A creature is goaded while a static ability applies

CR effective 2026-11-06. Extracts are in
[701.15 and 508.1](508.1cd-509.1bc-701.15-requirements.md),
[611.3](d091-zones.md) and [613.11](613-layers.md).

* Goaded is a designation. A permanent making another creature goaded
  creates the attack requirements relative to its own controller.
  Read the rule after characteristic changes. Removing the abilities
  of the affected creature does not strip the designation.
* The static instruction lasts while its source and applicable rule
  remain. Reevaluate an attachment when the host or the controller
  changes. An instruction to goad instead lasts until its controller's
  next turn.
* Each distinct goading player contributes the two requirements. Do
  not count two sources controlled by the same player twice. A
  repeated goad action by a player already goading the creature
  adds no duration or requirements.

Forge StaticAbilityContinuous.java applies Goad in its rules pass.
The engine reads it with the other combat rules. Use that same set
for declaration choices and for each seat's battlefield view.
