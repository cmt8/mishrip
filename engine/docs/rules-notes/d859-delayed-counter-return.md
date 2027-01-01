# D-859 Return a card at the next end step with one fewer counter

See [CR 603.7a–e](603-delayed.md), [CR 603.10a and 608.2h](d218-departed-counters.md),
[CR 122.2 and 122.6](122-counters.md), [CR 110.2a](608.2h-its-controller-that-player.md)
and [CR 614.12](614.12-enters-tapped-unless.md).

- Check whether the incoming controller cast the spell as the
  permanent would enter (CR 400.7d, 601.2a). A cast from any zone
  qualifies. A spell copy and a card returned by an effect do not.
- A dies trigger checks counters immediately before the permanent
  leaves. Use the last known count to set the amount for a delayed
  trigger. Do not read the counters on the new card in the graveyard.
- The delayed trigger fires once at the next end step. The ability’s
  controller puts the remembered card onto the battlefield under
  their control. It cannot find a card that left and came back.
- Entering with counters is part of the move, so counter replacement
  effects can change their number. With one counter before death,
  the card still returns and gets no counters from this instruction.
