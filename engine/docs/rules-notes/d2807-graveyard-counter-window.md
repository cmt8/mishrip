# D-2807. Check source counters when a group of cards reaches a graveyard

See the [Comprehensive Rules, 2026-11-06](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt) and [Moonshadow](https://mtg.wtf/card/ecl/110/Moonshadow).

- CR 603.2c, 603.4. A “while” clause in the trigger event checks the source counter count only when the event occurs. It is distinct from an intervening “if” clause. Removing counters afterward cannot undo the trigger. Gaining counters afterward cannot cause a missed event to trigger.
- CR 400.7, 404.1, 603.6c and 603.10. An arrival from anywhere checks the new objects in the graveyard. Use their owners and current characteristics, excluding tokens and copies of spells. Count one event for a simultaneous group with at least one qualifying card. Check the watcher after the event, so a watcher that dies in the same group does not trigger.
- CR 609.3 and 122.3. A counter-removal instruction can remove only counters still present when it resolves. Opposing +1/+1 and -1/-1 counters cancel as a state-based action.
