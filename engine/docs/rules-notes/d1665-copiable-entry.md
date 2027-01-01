# D-1665. Setting power and toughness as a permanent enters

Sources checked 2026-12-28 against the [2026-11-06 Comprehensive Rules](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt), CR 613.2a–c, 614.12, 616.1c, 707.2, 707.9d, 202.3b–c and the [Doctor Who release notes](https://magic.wizards.com/en/news/feature/magic-the-gathering-doctor-who-release-notes).

- Evaluate the filter against the proposed permanent, with its entering controller and current replacement decisions. In particular a replacement that copies **another** object on entry comes first (616.1c). The same-object update here is a normal entry replacement even though the source format uses a clone operation.
- At layer 1a, an as-enters effect setting power and toughness is copiable, including its accompanying changes to types. Recheck other entry replacements with those values. Later counters, type changes, characteristic-defining abilities and pumps apply normally. Never remove printed abilities as if this were the copy exception of 707.9d.
- The values remain after the source leaves, travel to later copies, and reset on a new object. A physical back face or meld retains its usual mana value. Copying that face does not take its alternate mana-value calculation.
