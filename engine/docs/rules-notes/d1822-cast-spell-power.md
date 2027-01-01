# D-1822 Power thresholds on a spell that triggered an ability

CR 603.2 and 608.2c,h. A triggered instruction's condition is evaluated as that instruction is reached. It neither changes what can trigger nor imposes a condition on the next instruction. The spell that caused the trigger is still on the stack by default. If another effect counters it, use the last characteristics of that specific stack object. A source that has left uses its own last known information independently (CR 113.7a).

CR 107.1b. Compare the signed power directly, so a negative value fails a zero minimum. Only direct numeric GE conditions on spell-event instructions enter this path. Unsupported events, comparison variables and other measures stay blocked. The tests cover both sides of both thresholds, simultaneous departure history for distinct objects, save and restore, and damage after an earlier counter instruction.
