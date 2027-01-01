# D-1274. Grant haste and an end-step ability to a spell copy

CR 400.7a, 603.2, 608.2h, 611.2, 613.1f, 707.2 and 707.10.
A spell cast from exile can be copied even if it leaves the stack
before the trigger resolves. Copy the stack object first and allow
new legal targets. For a permanent spell, the added haste and the
ability to sacrifice itself at the beginning of the end step follow
the copy onto the battlefield as it becomes a token.

These are grants, separate from its copiable values. A new copy of
that permanent does not inherit them. The trigger works from the
battlefield, belongs to its current controller, can be countered and
can trigger again at another end step if the permanent survives.
An instant or sorcery copy never receives either grant.
