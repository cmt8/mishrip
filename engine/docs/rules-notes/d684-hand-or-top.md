# D-684. Reveal a card from hand or the top of the library

[CR 113.7a, 401.5, 608.2c–d, 609.3, 701.20](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [Modern Horizons 3 release notes](https://magic.wizards.com/en/news/feature/modern-horizons-3-release-notes)

* The player can activate during their own turn when able to pay,
  including tapping the source and the other required creatures.
  The choice to reveal is made as the ability resolves, even if its
  source has left. Use the current hand and the current library top.
* The continuous permission to look at the top ends with the source.
  Leave its identity and object ID out of the top-card option. A player
  who still has permission sees it separately in the ordinary view.
  Only the selected card is publicly revealed. An empty zone supplies
  no option, and if neither zone has a card the instruction does nothing.
* Check the selected card in its original zone. A creature card moves
  through ordinary entry replacements, without being cast or played.
  A noncreature stays where it was.
