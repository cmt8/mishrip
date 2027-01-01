# D-2801. Removing every counter of one kind as an activation cost

See [CR 107.1a, 118.3, 118.11, 122.1, 500.7, 601.2f–h, 602.2b, 608.2h and 707.10](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt) and the [Sage of Hours ruling dated 2014-04-26](https://mtg.wtf/card/jou/50/Sage-of-Hours).

- Pay on activation before opponents receive priority. Removing all counters of one kind has no announced number. Zero counters is possible. If removal is prohibited and the source has counters of that kind, the player cannot make the full payment.
- Keep the source available for payment through any mana abilities. Use the count actually removed, including any remainder that does not earn a complete group. The engine's counter removal event records the actual number. No supported effect replaces removal with another event.
- Store that count on the activated ability. A copy reads the same count. Counters put on the source later and a subsequent zone change do not alter it. Grant one extra turn per complete group. A payment that earns none grants no turns.
- Restrict this payment to ordinary battlefield activations, with optional tapping and fixed mana. A cost referring to a separate host, additional payments on resolution or an unbound count remains unsupported. Tests in `forge_remove_all_counter_cost`.
