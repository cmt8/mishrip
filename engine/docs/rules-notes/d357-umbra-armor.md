# D-357 — Umbra armor

[Comprehensive Rules effective 2026-11-06](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[replacement choices](614-616-replacement-prevention.md),
[destruction](701-regenerate.md) and [state-based actions](704-sba.md).
Paraphrases follow.

* CR 702.89a, 701.8. While its Aura enchants the permanent, the
  ability replaces destruction with clearing that permanent's marked
  damage and destroying the Aura. This is mandatory. Lethal damage,
  deathtouch and explicit destruction count. Zero toughness,
  sacrifice and an illegal attachment do not.
* CR 701.19, 704.5g–h. This is independent of regeneration and
  still works when regeneration is forbidden. It neither taps the
  permanent nor removes it from combat. The ability does not remove
  counters or undo damage dealt to other objects.
* CR 614.5, 614.17c, 616.1. The affected permanent's controller
  chooses between applicable replacement effects, including several
  Auras. Apply the chosen effect once. The new destruction of the
  Aura can itself be replaced, and an indestructible Aura survives.
  An indestructible enchanted permanent has no destruction to replace.
* CR 603.10a, 704.5. Read the replacement before simultaneous
  departures. An instruction destroying both permanents can still
  be replaced for the enchanted one. A single Aura leaves only once.

Forge CardFactoryUtil.java translates the keyword into a destruction
replacement for the enchanted card with HealDamage and Destroy Self.

* CR 303.4e, 611.3a and 613.1f. An Aura's controller can be
  different from the controller of its host. If a static grant depends
  on control of the host, test the host's current controller. A
  granted instance of the same replacement stops applying when the
  source of the grant leaves or loses its ability.
