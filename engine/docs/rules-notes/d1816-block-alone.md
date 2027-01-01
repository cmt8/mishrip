# D-1816 Require a second distinct blocking creature

[Comprehensive Rules](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt) 506.5, 509.1b–c and 802.4b require another declared blocker controlled by the same defending player. It may block a different attacker. Two creatures with this restriction can block together. Additional block assignments from one creature still count as one blocker. A restriction always wins over a requirement. The combined attack and block wording adds the independent attack restriction too (CR 508.1c).

A legal set of blockers either excludes all creatures with the restriction or contains at least two creatures. The declaration solver checks both possibilities before maximizing requirements. With one slot per creature, cap the unused slots at the number of candidates minus two. For multiple slots, subtract creatures already committed, then require the remainder through first assignments from distinct unused creatures. Only first assignments can satisfy this bound. Both branches retain attacker-specific minima, maximums, taxes and requirements.

The declaration tests extend the exhaustive comparisons with both restrictions and extra slots. The gameplay tests cover separate attackers and defenders, compulsory blocks, a global blocker limit and restoring the game between choices.
