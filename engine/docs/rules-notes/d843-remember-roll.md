# D-843 Reflexive triggers remembering a roll

See [CR 603.3, 603.12](d106-reflexive-and-lasting-triggers.md),
[CR 706.1–4](d181-roll-dice.md) and
[CR 608.2b](608-resolution.md).

* Roll the die as the original ability resolves. A reflexive trigger
  for rolling it triggers then. Capture the result, including any
  applicable modifier, separately from the event that caused the roll.
* Choose targets when putting that trigger on the stack, after the
  roll. The players can respond now. Check each chosen target again
  when that trigger resolves. A copy retains the captured result.
* Forge's RememberSVarAmount reads the result of this RollDice. Its
  Execute instruction reads Count$TriggerRememberAmount. An unrelated
  variable or a direct reference to an expired roll remains unsupported.
