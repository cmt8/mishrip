# D-2145 — Step triggers checking whether this permanent entered this turn

CR 603.4, 603.3a and 608.2a. A battlefield step trigger with this
intervening condition checks its own entry, both as it would trigger
and on resolution. A departure in response uses the original identity's
entry history (CR 608.2h, 400.7). A new object need not share that history.

CR 502.1 and 702.26. Phasing changes status. It neither causes an entry
nor changes identity or counters. The next normal untap of the player
who controlled it as it phased out returns it.

D-250 review. Kaito Shizuki has an unrestricted Phase trigger in Forge.
TriggerPhase.java checks ValidPlayer when supplied. Absent this field
the trigger can also fire on another player's turn. The [Kamigawa:
Neon Dynasty release notes](https://magic.wizards.com/en/news/feature/kamigawa-neon-dynasty-release-notes-2022-02-09)
and Oracle specify only its controller's end step. Pin both inputs and
supply the missing restriction. Other unqualified step triggers still
watch every player's step.
