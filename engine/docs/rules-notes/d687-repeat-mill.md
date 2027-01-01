# D-687. Token creation followed by a repeating mill

[CR 608.2c, 609.3, 701.17, 701.6](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and the [Modern Horizons 2 release notes](https://magic.wizards.com/en/news/feature/modern-horizons-2-release-notes-2021-06-04)
for Grist, the Hunger Tide.

* Make the token, then mill one card. Each step has its own replacements.
  If any matching card was milled during that instruction, put one loyalty
  counter on the source and repeat the whole process. Even a doubled mill
  makes one test and at most one new iteration.
* Perform the repeat even if the counter cannot be placed, including when
  the source has left the battlefield. Each test sees only the objects
  from the current mill. The final token is created even if the library
  is empty. Milling an empty library does not cause a loss.
* A replacement that moves a milled card to a public zone instead leaves
  it available to this test. A hidden card cannot satisfy the type check.
  Resolve the full ability before putting waiting triggers on the stack.
