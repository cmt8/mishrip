# D-737 — Copies of chosen permanents

[CR 111.12, 603.7c, 608.2b, 707.2 and 707.9](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [the Journey into Nyx rulings for Twinflame](https://magic.wizards.com/en/news/feature/release-notes-2014-04-23).

* Determine all legal targets at resolution and copy their copiable
  values. Skip illegal targets without looking up departed values.
  Apply exceptions to each copy. An exception granting haste
  persists if another effect copies the resulting token.
* Collect the tokens actually created, including any extra ones from
  replacements. A single delayed ability tracks those tokens for
  the next end step. It does not track unrelated copies made later.
  Tokens that have already left cannot be exiled again this way.
* Forge's CopyPermanent with AddKeywords and AtEOT distinguishes
  these copy exceptions and the delayed action from a temporary
  keyword grant and a triggered ability on each copy.
