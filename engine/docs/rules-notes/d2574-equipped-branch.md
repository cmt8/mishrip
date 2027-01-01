# D-2574. Equipment on the target as an ability resolves

[CR 301.5a, 603.3d and 608.2b–d,h](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
Choosing the target is part of putting the triggered ability onto
the stack. The target can belong to any player. Equipment can become
attached or detached before the ability resolves. Check the target's
legality first. If it is legal, check its attachments as the branch
is reached. When the branch calls for one keyword the controller of
the ability chooses it on resolution. The alternative grants both
without a choice. Removing the Equipment after that point does not
change the grant.

Keep the existing target, conditional and keyword choice instructions.
Only allow an attachment query at the start of a mode with one
target creature. A later test, after the creature may have left,
would require attachment history that a snapshot of characteristics
does not contain. Keep rejecting those tests.
