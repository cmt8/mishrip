# D-2505. Planning the next declaration question

[CR 509.1a–c, 509.1d–g](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt) and [D-667](d667-additional-blocks.md).

A creature permitted to block several attackers makes one declaration with several possible assignments. The order of its empty slots is immaterial to the rules. A sequential client submits its actual blocks first. Declining ends that creature's remaining assignments. A later creature remains independent.

When planning one question at a time, a decline must leave a legal completion with *all* remaining slots of this creature unused. The whole-board solver still permits nonsequential editing of interchangeable slots. Test both against complete declarations, including the case where a blocking requirement can be met in either slot.
