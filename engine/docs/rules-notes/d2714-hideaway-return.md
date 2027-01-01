# D-2714. Return the linked hideaway group on departure

- [CR 702.75a](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
  and the [Streets of New Capenna release notes](https://magic.wizards.com/en/news/feature/streets-new-capenna-release-notes-2022-04-20).
  Hideaway looks at the top cards, exiles a choice face down and
  puts the remaining cards on the bottom in random order. Tapped
  entry is a separate ability.
- CR 400.7, 603.6c, 607.2a and 607.3. The departure trigger can find
  only cards still in exile from that specific permanent's printed
  hideaway trigger. A copied entry trigger can add more than one
  card to this group. Return all of them. If the leave trigger has
  already resolved, a later hideaway resolution can still exile a
  card, but returning the source to play creates a new object and
  cannot recover that earlier card.
- CR 400.3, 402.3, 406.3 and 708.9. Put each card into its owner's
  hand even if control of the permanent changed. Moving a face-down
  card between exile and a hand does not require revealing its face.
  Existing permission to look at the exiled card expires when it
  leaves exile.
