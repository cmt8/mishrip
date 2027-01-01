# D-912 Instantiate variable-power tokens with printed toughness

See [CR 111.3, 608.2h, 614.16, 707.2](d206-sized-tokens.md)
and [CR 603.7c](603-delayed.md).

- A creating effect can supply only a token's power. Use the
  numeric toughness printed in its Forge template. Both values
  become copiable characteristics of the created token.
- Read the source's counter count when instructed, after any
  prior counter placement and its replacements. Subsequent
  changes to that source do not resize the token.
- Remember the actual tokens created for a later sacrifice,
  including additional tokens from a creation replacement.
  A later copy is a separate object.
- Require exactly the missing token stat. An ordinary token
  cannot be used with an override, and a token with two
  unspecified stats still requires both.
