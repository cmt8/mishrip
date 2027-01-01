# D-1852 Private library looks counted by artifact subtype

* [CR 608.2g–h](608-resolution.md) and [D-707](d707-library-casts.md). Count the permanents with the specified subtype controlled by the resolving ability’s controller. Count after costs and responses. Zero means no cards are inspected. With a short library, inspect only the cards available.
* Check the chosen spell face against the inclusive mana value bound (CR 601.3e). Casting is immediate and optional. Apply the existing free casting procedure including targets and additional costs. Move just the remaining cards to the bottom in random order.
* [CR 400.2 and 401](400-hidden-information.md). A positive look is private whether or not any card can be cast. Opponents and spectators see no inspected identities. Retain the private choice even if every card fails.
* Translation requires an activated ability, an exact controlled subtype count, private look, single optional free spell, fixed inclusive limit, random bottom and cleanup. Other scopes or predicates remain unsupported.
