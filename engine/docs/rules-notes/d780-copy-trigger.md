# D-780 — Triggered abilities added by a copy effect

See [CR 707.2, 707.5, 707.9a](707-copies.md),
[CR 113.7a, 603.2–3, 608.2b, 701.21](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [copy exceptions](d371-copy-ability.md).

* The entering permanent has the extra triggered ability only if
  it copies something. That ability belongs to the resulting
  permanent. Its catalog identity still points back to the original
  grant. It is part of what a further copy copies.
* A target event triggers before the spell resolves. Sacrificing
  the copy on resolution of the trigger does not sacrifice the
  copied original. A spell with no remaining legal targets will
  not resolve. Declining the initial copy supplies no such trigger.
* Forge CardFactory reads AddTriggers from the original definition
  and transfers their supporting variables via AddSVars. Compile
  each trigger in the granted ability context. Verify explicitly
  supplied supporting names rather than ignoring unknown actions.
