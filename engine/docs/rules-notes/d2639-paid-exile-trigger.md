# D-2639. Optional payment after a replacement exiles a creature

See [CR 118.12, 603.12, 614.6, 616.1 and 701.7](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[the earlier exile trigger](d1620-exile-for-token.md) and the
[Strixhaven release notes](https://magic.wizards.com/en/news/feature/strixhaven-school-mages-and-commander-2021-edition-release-notes-2021-04-16)
for Valentin, Dean of the Vein.

- Test the dying permanent's last characteristics and controller.
  The affected permanent's controller chooses the applicable
  replacement. If another effect sends it to exile first, this
  replacement never applies and cannot create a trigger.
- Each qualifying permanent exiled this way supplies one reflexive
  trigger. Keep its controller even if the source leaves at the
  same time. Allow responses before any payment.
- Its controller chooses whether to pay on resolution. A payment
  creates one token using ordinary token replacement effects.
  Declining leaves the exiled card where it is and the player pays
  nothing. Each trigger has its own choice.
