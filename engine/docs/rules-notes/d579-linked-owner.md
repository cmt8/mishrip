# D-579 — Token for each owner of the exiled cards

See [CR 113.7a, 202.3, 400.7, 607.2a, 607.3, 608.2](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [Zendikar Rising release notes](https://magic.wizards.com/en/news/feature/zendikar-rising-release-notes-2020-09-10)
on Skyclave Apparition.

* The enters and leaves triggers are independent. If the source is
  removed in response to the enters trigger, the leaves trigger can
  resolve without an exiled card. The enters trigger can still exile
  its legal target.
* Check cards still in exile linked to this source as the leaves
  trigger resolves. Use owners and the cards' mana values in exile.
  An absent card contributes nothing. If there are no cards, there
  are no tokens.
* Copies of the enters ability may have exiled multiple cards.
  Create one X/X token per distinct owner. Each X uses the sum for
  all the linked cards, regardless of who created the token.

Forge remembers the ChangeZone result for a Token instruction that
reads RememberedOwner and the exiled card's mana cost. The link is
specific to the pair of triggers on one object.
