# D-1840 Copy a sacrificed permanent and remember the resulting tokens

CR 603.10a, 608.2h and 707.2. A sacrifice trigger can refer to the
permanent just before the sacrifice. Its copiable values supply the copy.
A permanent destroyed without being sacrificed does not match. The
original trigger tests the nontoken requirement, so sacrificing a copy
cannot start a new chain.

CR 603.7, 611.2a and 614.6. Give haste until cleanup to tokens in this
creation event after replacement. Fix their identities now, including
additional copies. The delayed ability triggers at the beginning of this
controller's next end step even if the original source has left. It gives
one payment choice for the batch. On nonpayment the controller sacrifices
only the surviving tokens they control under CR 701.21a. The script's
cleanup clears local memory once the delayed ability has its own list.

The recognized shape requires an individual sacrifice, a temporary haste
grant, a fixed mana payment by the trigger controller, and cleanup. Mixed
payers, other durations and additional instructions remain unsupported.
