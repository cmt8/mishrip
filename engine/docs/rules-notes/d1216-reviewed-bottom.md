# D-1216. A reviewed random library order

[CR 108.1, 401.4, 606.4, 608.2c and 701.20](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
(effective 2026-11-06). See [D-250](d250-reviewed-imports.md).

A look at the top of the library gives its controller private information.
The player can reveal a qualifying card to take it. When the effect
specifies a random order for the remainder, that instruction supersedes
the usual choice of order. Randomize only the remainder, keep those
cards at the bottom and preserve the untouched cards above them. This
does not shuffle the library.

The reviewed activation omits the field for a random remainder. Use
the correction only with both known input revisions. Other discrepancies
between the script's order and the Oracle instruction remain blocked.
