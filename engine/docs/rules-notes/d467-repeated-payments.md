# D-467 — Repeated loss, sacrifice or discard

[CR 101.4, 117.5, 118.12, 608.2, 701.9, 701.21 and 704.4](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and the [Hour of Devastation release notes](https://magic.wizards.com/en/news/feature/hour-devastation-release-notes-2017-06-30).

- X is determined once. For zero iterations no one chooses or acts.
- For each iteration, the opponents choose in active-player order.
  Each can take the loss even with cards and permanents to spare.
  A discard is announced without revealing the hand card. A chosen
  permanent is public. Choices must stay visible to later choosers
  until the simultaneous event is formed.
- Commit the whole iteration as one batch. Offer choices again using
  the resulting state only after replacements and moves have settled.
  Triggers see each event, but there is no priority pass, trigger
  placement or state-based check between iterations. A player at zero
  life can still have a choice in the next iteration.
- Use the same zone transitions for a discard or sacrifice as other
  resolving effects. No card should be selected twice after moving.
