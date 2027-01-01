# D-1152 Resolving the difference between power and toughness

See [base power and toughness](d119-base-pt.md),
[entry triggers](d584-entry-cause.md) and
[resolution](608.2h-its-controller-that-player.md).

* CR 107.1b, 208.1, 613.4. Negative power or toughness contributes
  its actual signed value to the calculation. Compute the absolute
  difference after applying all relevant effects. A tie gives zero.
* CR 603.6a, 608.2h. Compare the creature's characteristics at
  resolution. If it left, use the same object's last known values.
  Returning the card to the battlefield creates a new object.
* CR 119.3. Resolve the resulting life loss as an ordinary instruction,
  including any applicable replacements.

See `forge_entering_stat_difference.rs` for changes in response,
negative values, departures and unsupported formulas.
