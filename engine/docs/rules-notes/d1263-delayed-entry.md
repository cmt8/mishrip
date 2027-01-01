# D-1263. Delayed entry counters and temporary keywords

See [D-110](d110-mana-riders.md), [Baldur’s Gate release notes](https://magic.wizards.com/en/news/feature/commander-legends-battle-baldurs-gate-release-notes-2022-06-01) and
[CR 106.6, 122.6, 400.7, 500.4, 603.7, 611.2, 614.12, 707.10 and 800.4m](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
(effective 2026-11-06).

- A mana ability may create a delayed trigger for each unit it
  produces. Check the spell filter at payment. Its source can be
  absent when the mana is spent and when the trigger resolves.
- Each resolved trigger creates its own entry replacement for the
  exact spell still on the stack. Countering one trigger does not
  remove the others. A direct copy of the spell receives none.
- Apply the counter as the spell enters, including other counter
  replacements. Carry each accompanying ability grant to that
  permanent alone. The controller of the resolved trigger determines
  when the grant ends, independently of control of the permanent.
  Counters stay when the duration ends.
