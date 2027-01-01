# D-484. Choosing the same mode several times

[CR 700.2a, c–d, 601.2b–c, 608.2b–c, 707.10](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
govern a spell that explicitly allows repeat choices. Ordinary modal spells
retain distinct selections. A repeated mode acts like several copies of
that instruction in the printed list. Announce the combination once, in
printed order. Separate instances can choose the same target. An illegal
mode cannot be chosen even once.

Announce each instance's targets before costs. Preserve each instance
when copying the spell, including its own target slots. On resolution an
illegal target does not cancel other valid targets. Do nothing if all
chosen targets are illegal and the spell had at least one target.
Instructions with no targets still resolve if any target remains legal.
A repeated instruction may affect the result of a later one.

Limit this implementation to a fixed count on a spell with no mode
prices, alternative count or choice restriction. List each combination
once, without permutations. Do not infer this permission from the number
of modes or extend it to point budgets or a variable X.

CR 118.12a and 608.2h also apply within a repeated mode. An “unless”
instruction offers a payment, then acts if unpaid. The payer can still
be found from the last controller of a spell that was legal at the
start of resolution and was countered by the previous mode. Paying
the second time cannot restore that spell. See also the
[release notes on order, copies and legality](https://media.wizards.com/2025/downloads/SPM_Release_Notes_Dl1UJsBTRE/EN_MTGSPM_ReleaseNotes_gwdWVhPlTi.pdf#page=27).
