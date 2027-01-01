# D-657. Measuring excess damage for a later instruction

[CR 120.4, 120.6, 120.10, 603.3, 608.2b–c, 701.14 and 702.2](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[the fight rules](d133-fight.md), [unspent mana](d502-unspent-mana.md),
[Avatar release notes](https://magic.wizards.com/en/news/feature/avatar-the-last-airbender-release-notes)
and [Outlaws of Thunder Junction release notes](https://magic.wizards.com/en/news/feature/outlaws-of-thunder-junction-release-notes).

Measure the damage actually dealt by this instruction after damage
replacement, prevention and redirection. Use the recipient's pre-damage
toughness less damage already marked, or one for a source with deathtouch
if that is less. Indestructible does not change the threshold. Count
damage even when it has other results such as -1/-1 counters. For a
planeswalker use the loyalty before damage. For both use the smaller
threshold. Damage to a player never counts. Combine simultaneous damage
to the same recipient before subtracting the threshold once.

An instruction specifying the opposing fighter, or the original target,
only checks that permanent. An unrestricted instruction checks actual
recipients. The next instruction creates its own replaceable event.
Keep fight damage simultaneous and do not count later damage from
prevention abilities. An independent mana retention rule lasts until
end of turn even if the fight failed or there was no excess. All targets
being illegal prevents the entire resolution.
