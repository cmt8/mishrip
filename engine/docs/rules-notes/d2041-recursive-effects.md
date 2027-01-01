# D-2041 Limit the stack used by nested grants

See [D-1519](d1519-zone-translation-stack.md),
[Forge effects](../forge/effects.md), CR 608.2g, 707 and 111.

- The compiler may encounter multiple nested triggers before a
  missing rule blocks a definition. Only a play instruction needs
  the temporary storage for its casting permissions. Likewise,
  token and copy instructions need independent storage.
- Move these branches out of the recursive effect dispatcher.
  Keep the same parameter reader, target order, conditions and
  block reasons. This is a storage change only.
- Compare the complete catalog samples and blockers, and all
  card and token compile results, before and after extraction.
  Exercise nested scripts in an unoptimized build on the ordinary
  8 MiB stack, including scripts expected to stay blocked.
