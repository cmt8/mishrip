# D-1812 Filtering creatures by total power and toughness

See [CR 107.1b, 208.1, 601.2c, 608.2b and 613.4](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

- Add the signed final values, including counters and continuous
  effects. Use a wider signed integer for the sum. A missing stat
  cannot satisfy the comparison.
- Use the entire interval for eligibility at announcement and again
  on resolution. A mass effect compares each current creature to
  the same interval when the spell or ability resolves.
- Accept fixed comparisons for creature selectors. Reject unknown
  operands, contradictory bounds, circular continuous effects
  and filters for cards outside the battlefield.
