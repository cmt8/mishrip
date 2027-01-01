# D-1142 Doubling each type of unspent mana

See [CR 106.1b, 106.3, 106.6, 106.7, 106.12, 605.2–3, 701.10f](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [the payment planner](605-mana-abilities-costs-and-yields.md).

* Pay the activation cost first. For each type still in the pool,
  including colorless, add the same amount of that type. With
  no mana left the ability resolves without producing mana.
* Restricted and rider-bearing mana counts. The new units come from
  the doubling permanent. They have neither the restrictions nor
  the additional effects of the existing units. Do not alter the
  original units or their sources.
* This is one production event with the actual types. Ordinary
  multipliers and tap triggers still see it. For a reflection
  check the current pool without paying the activation cost.
* For an ordinary spell payment, first test plans that need no
  doubler. Otherwise reserve the tap and a real allocation from
  floating mana and simple fixed taps. Test the remaining payment
  with the extra units included. Follow D-066's conservative
  planning limit. Forecast a single doubler at a time, and let
  players float more complicated sources with priority. During
  payment, simulate the actual allocation before offering it.

Forge `Special DoubleManaInPool` uses one tap and a fixed generic
price. Exercise a mixed pool, payment allocation, restricted mana,
replay and no production in `forge_double_pool.rs`.
