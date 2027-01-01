# D-119 part 2: a condition about one object (rules read 2026-11-21, CR effective 2026-11-06)

- **608.2b** If the spell or ability specifies targets, it checks whether the targets are still legal. […] Illegal targets, if any, won’t be affected by parts of a resolving spell’s effect for which they’re illegal. Other parts of the effect for which those targets are not illegal may still affect them. […] If part of the effect requires information about an illegal target, it fails to determine any such information. Any part of the effect that requires that information won’t happen.
  -> "if it's a Goblin" about a target that was illegal as resolution began: neither the instruction nor its "otherwise" happens (`Condition::Is` decides nothing; not "it isn't a Goblin")
- **608.2c** The controller of the spell or ability follows its instructions in the order written. […]
  -> the condition is judged as its instruction is reached, after the instructions before it ("Destroy target land. If that land was nonbasic, …": after the destruction)
- **608.2h** If an effect requires information from the game (such as the number of creatures on the battlefield), the answer is determined only once, when the effect is applied. If the effect requires information from a specific object, including the source of the ability itself, the effect uses the current information of that object if it’s in the public zone it was expected to be in; if it’s no longer in that zone, or if the effect has moved it from a public zone to a hidden zone, the effect uses the object’s last known information. See rule 113.7a. […]
  -> the object as it is while it is where the effect expects it (the target where it was targeted, the source, the triggering object); otherwise its last known information (`TargetInfo`, the source's and subject's last known characteristics)
- **113.7a** […] if the source is no longer in the zone it’s expected to be in at that time, its last known information is used. […]
  -> "if this creature …" after this creature left: as it last was
- **603.10a** Some zone-change triggers look back in time. These are leaves-the-battlefield abilities, […]
  -> "whenever another creature you control dies, if it was an Elemental": the creature as it last existed on the battlefield (Forge `TriggeredCardLKICopy`); Forge's plain `TriggeredCard` there is the card in the graveyard, not compiled
- **400.7** An object that moves from one zone to another becomes a new object with no memory of, or relation to, its previous existence. […]
  -> a target an earlier instruction moved is not the object targeted any more: such a condition is not compiled
- **607.2d** / D-076: "of the chosen type" means the choice of the ability's source: the selector is bound (`chosen::bind_for`) before it is matched
