# D-1389 — Solo attacks and unblocked attacks against a player

Read [declarations](508.1-509.1-declarations.md),
[unblocked attackers](d459-unblocked-attacks.md),
[setting life](d812-set-life.md), [assignment](d273-combat-assignment.md)
and [CR 119.5, 506.5, 508.1c–d, 508.4, 509.1h, 509.3g, 510.1,
510.4 and 611.2a](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

* A creature that can attack only alone may stay home. If declared
  as an attacker it must be the only creature declared. Count the
  whole declaration across destinations. Maximize requirements among
  the declarations obeying this restriction. An attacking entrant
  was never declared, so it can attack alongside other creatures.
* At the end of declaring blockers, the trigger for attacking a
  player and going unblocked includes attacking entrants. Exclude
  attacks on planeswalkers and battles, and don't check again if
  a blocker later leaves.
* Set the attacked player's life on resolution through ordinary
  life gain or loss. The triggered ability remains even if its source
  leaves. It also prohibits that particular object from assigning
  combat damage in any damage step this combat. Other attackers
  assign normally.
