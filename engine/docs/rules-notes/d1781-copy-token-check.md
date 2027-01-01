# D-1781 — Check token status on an upkeep copy trigger

CR 603.4 checks an intervening “if” as the ability triggers and again
as it resolves. Token status is separate from the copiable values. A
card entering as a copy of a token can trigger a nontoken check. A token
copy has the ability too, but fails that check. See
[CR 707.2 and 707.9a](707-copies.md). The added ability becomes part of
the copiable values. There is no restriction on another card copying the
result, including the additional ability.

CR 113.7a and 608.2h use the source as it last existed when it leaves
before resolution. Use the token status and copiable values at that point.
Phasing likewise uses the stored information while the source is treated
as nonexistent (CR 702.26b). If it is present, consult the object again.
