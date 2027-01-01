# D-1780 — Keep payment-dependent follow-ups inside the chosen branch

CR 118.12 makes “unless” an optional cost followed by an instruction if it
wasn't paid. “You may … If you do …” uses the opposite condition. Under
118.11 a replacement changing how a cost is paid doesn't undo the payment.
There is only one choice and one payment. CR 608.2b–d checks targets first
and performs the instructions in order, without priority between them. The
payer can differ from the spell's controller. In particular, if a spell's
controller pays to avoid a counterspell, the controller of the counterspell
still performs any resulting surveil.

Under 608.2h, an amount first needed after sacrificing a source uses its
last known characteristics. An X shared with an earlier instruction (such
as a payment amount) instead keeps the value already computed for it.

Forge's `UnlessResolveSubs` selects a branch by payment independently of
`UnlessSwitched`, which affects only the parent instruction. Its absence
continues to mean that the next instruction occurs in either case. See
[effect parameters](../forge/effects.md) and AbilityUtils.handleUnlessCost.
