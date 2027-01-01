# D-1113 — Choose which permanents untap under overlapping limits

[Comprehensive Rules, November 6, 2026](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
101.2, 114.4, 122.1d, 502.1–4, 611.3a, 613.11, 701.26b.
See [D-179](d179-untap-static.md), [D-196](d196-untap-others.md)
and [D-1131](d1131-untap-group.md).

* Apply phasing and day/night before determining what will untap.
  Check each static ability with its source's status at this point.
  A tapped source that will untap does not turn on a conditional
  limit retroactively. A permanent that cannot attempt to untap
  does not compete for a slot. Already untapped permanents do not
  compete either.
* CR 502.3 normally untaps all the active player's permanents. For a
  limit that applies during that player's untap step, choose among
  their tapped candidates. Retain all applicable limits at once.
  Two copies of the same limit do not increase the allowance.
  We read overlapping limits as requiring a set to which no more
  eligible permanents can be added. For example, with a one-land
  limit and a one-creature limit, the active player may select a
  land creature, using both allowances, or separate cards using one
  allowance each. Unrestricted objects must still untap.
* Process all selected permanents simultaneously, including any that
  untap during someone else's turn. A stun replacement applies only
  after the set is fixed. Consuming a stun counter does not open a
  slot. An unselected object's stun counter remains. One-shot
  restrictions expire normally. There is no priority during the step.

Invented games in `tests/forge_untap_limits.rs`.
