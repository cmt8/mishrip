# D-2609. Distributing a turn's count at resolution

[CR 101.2, 122.6, 603.4, 608.2c–d, 608.2h, 700.4, 704.5d](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [March of the Machine: The Aftermath release notes](https://magic.wizards.com/en/news/feature/march-of-the-machine-the-aftermath-release-notes).

- An end step trigger conditioned on a creature having died checks that
  condition both at the start of the step and when it resolves. Deaths
  in response increase the count for an existing trigger. Count deaths
  of all players' creatures, including tokens and cards no longer in the
  graveyard.
- The life gain and the number of counters use the death count.
  Replacing or preventing the gain does not change that count.
- There are no targets. As in [D-2101](d2101-distribute-departed-counters.md),
  allocate the full count at resolution among current creatures the
  controller controls that can receive counters. Zero shares skip a
  creature. Apply positive shares together through placement replacements.
  If there are no eligible creatures, the earlier gain still happened.
