# mishrip

Rip open Magic booster packs from across the game's history, on the desktop or in a
browser. Packs are filled from print sheets and published odds, and their cards lie in the
order of real packs. The cards, with their pictures from [Scryfall](https://scryfall.com), are
thin slabs in 3D that you can turn in the light, and every kind of foil shines in its own way.

So far there are nine:

- **Boosters from 1993:** Limited Edition Alpha, Limited Edition Beta, Unlimited Edition and
  Arabian Nights
- **Collector boosters:** Tarkir: Dragonstorm, Edge of Eternities, Lorwyn Eclipsed, Secrets of
  Strixhaven and Reality Fracture

## Run it

On the desktop:

```sh
cargo run --release
```

In a browser:

```sh
rustup target add wasm32-unknown-unknown
cargo install --locked trunk
trunk serve --release --open
```

`trunk build --release` writes a static site to `dist/`, which works from any folder of any
web server. If trunk times out while it downloads wasm-bindgen, install that yourself with
`cargo install --locked wasm-bindgen-cli@VERSION`, using the version of `wasm-bindgen` in
`Cargo.lock`.

Cards and packs need OpenGL 3.1 or WebGL 2 to be drawn in 3D. Where that is missing they
stay flat, and everything else works as usual.

To open the same packs again, give a seed: `cargo run --release -- --seed 61`, or `?seed=61`
in the browser.

| To | Do this |
| --- | --- |
| tear a pack open | drag across its top, tap it, or press Space |
| see the next card | click the card, or press Space or → |
| go back a card | press ←, or click it in the row below |
| let a card catch the light | move the mouse over it |
| look at it from all sides | drag it; with a flick, or F, it turns over |
| spread out the whole pack | press Esc |

## Where the odds come from

The Odds button shows the exact chances for every slot, with links to the sources.

**The packs from 1993** are cut from the real 11 × 11 print sheets, which
[The Collation Project](https://www.lethe.xyz/mtg/collation/index.html) worked out. Cards come
off a sheet in strips, so neighbours on the sheet end up together in the pack. Alpha, Beta and
Unlimited have basic lands on all three sheets, which is why one Alpha pack in 24 has an Island
where its rare should be. Arabian Nights has only two sheets. What counts as rare today is
simply on the uncommon sheet less often.

**Collector booster** slots use the percentages that Wizards published for each set. Within a
slot, a rare is usually twice as likely as a mythic, which reproduces those figures.

**The order of the cards** is that of real packs, as The Collation Project describes it for
1993 and as videos of opened packs show it for the collector boosters. Not every pack keeps the
best for last:

| Pack | From the first card to the last |
| --- | --- |
| Alpha, Beta | commons, uncommons, rare |
| Unlimited | uncommons, rare, commons |
| Arabian Nights | uncommons, commons; in some packs the other way round |
| Tarkir: Dragonstorm | token, the best cards, land, uncommons, commons |
| the other collector boosters | commons, uncommons, land, the best cards, token or art card |

Some of it is not known for certain:

- There are 500 copies of each serialized card. Wizards only says that they are in fewer than
  1% of packs. mishrip divides by
  [MTGPrice's estimates](https://blog.mtgprice.com/2026/10/09/the-six-million-pack-question-and-some-potential-answers/)
  of how many packs exist, which gives 1 in 9,800 to 1 in 12,000. The odds of Reality
  Fracture's facet foils come from their number of copies in the same way.
- Sothera in singularity foil is set to 1 in 2,000 packs, which is MTGPrice's guess.
- Strips from the old sheets are two to five cards deep, or three to four for Arabian Nights.
  Every depth is taken to be equally likely.
- Alpha's common sheet was reconstructed from opened packs. Its uncommon and rare sheets are
  Beta's, adjusted for the cards Alpha lacks.
- A few Unlimited packs are said to begin with the rare. None of 23 packs opened on video did,
  so 1 in 12 is a guess. Of as many Arabian Nights packs, 3 began with the commons.
- The sheets of collector boosters are treated as shuffled, and all token faces as equally
  likely. Only Reality Fracture's echoed pairs are known to stay together.

And some of it looks different from the real thing:

- The foils are modelled on photos and videos of real cards. Colours and the kind of pattern
  follow those, but where exactly a shard, a planet or a scale sits is made up, and different
  in every pack.
- In real packs of Alpha, Beta and some of Arabian Nights, the cards face the back of the
  wrapper. Here they always face you.
- Scryfall has one picture of each art card. Often that is the signed one, so an ordinary art
  card can show a signature.
- Japanese ghostfire cards in halo foil are shown in English, for lack of a picture.
- Tokens and art cards have the usual Magic back. Real tokens have another token there, and
  art cards the name of the artist.

## Add a pack

1. Describe it in `products/`. A product has sheets, which are lists of Scryfall collector
   numbers, and slots that draw from them, listed in the order in which their cards lie in the
   pack. `lea.toml` shows printed sheets in order, `sos-collector.toml` groups of cards with
   weights, `fra-collector.toml` cards that come in pairs, `eoe-collector.toml` cards in
   Japanese, and `arn.toml` packs that do not all have the same order. With `expect`, the next
   step fails if Scryfall lists a different number of cards than you think.
2. Save a picture of the closed pack in `crates/app/assets/packs/`: WebP, 784 × 1400, with the
   pack 1376 pixels high in the middle and nothing around it. Add it to `PICTURES` in
   `crates/app/src/wrapper.rs`.
3. Run `cargo run -p mishrip-fetch`. It looks the cards up on Scryfall and writes `data/*.json`.
4. Add the new file to `catalog()` in `crates/core/src/lib.rs`.

A finish that no other set has yet also goes into `Finish` in `crates/core/src/product.rs`,
and how it reflects light into a small shader in `crates/app/src/shaders/films/`.

`cargo test --workspace` then clicks through the pack at several window sizes, and opens it
150,000 times to check that the cards agree with the calculated odds.

| Crate | What it does |
| --- | --- |
| `crates/core` | products, sheets, and opening a pack |
| `crates/fetch` | turns `products/*.toml` into `data/*.json` |
| `crates/app` | the app itself, made with [egui](https://github.com/emilk/egui) |

## Rules to keep to

[Wizards' Fan Content Policy](https://company.wizards.com/en/legal/fancontentpolicy) allows
this as long as it stays free, shows the notice below, and does not turn into another game.
Logos that are part of Wizards' artwork must be left in. It does not cover what belongs to
others, so sets made with another brand, such as The Hobbit or Star Trek, are left out.

[Scryfall](https://scryfall.com/docs/api/images) asks that card pictures are not distorted,
recoloured or covered, and that the artist and copyright line stays visible. So the picture
itself is not changed: a card that nobody touches lies flat in its own colours. Only in the
hand does it tilt and reflect light, as a real one would, and the reflections are faint over
that line.

There is one exception, smaller than a letter. Between the code of the set and the language,
real foils have a star where other cards have a dot. Scryfall shows both with the same
picture, nearly always the one with the dot, so on foils mishrip puts a star in its place. The
artist and the copyright stay as they are.

## Credits

mishrip is unofficial Fan Content permitted under the Fan Content Policy. Not
approved/endorsed by Wizards. Portions of the materials used are property of Wizards of the
Coast. ©Wizards of the Coast LLC.

- Card data and pictures come from Scryfall, which does not endorse mishrip.
- The collector boosters are Wizards' own product pictures. Their art is by Michal Ivan
  (Tarkir: Dragonstorm), SchmandrewART (Edge of Eternities) and Magali Villeneuve (Secrets of
  Strixhaven). Wizards does not seem to name the artists of the other two.
- The packs from 1993 are redrawings of Wizards' designs, traced from photos of real ones.
  Alpha and Beta came in the same wrapper. To use a scan instead, replace the picture in
  `crates/app/assets/packs/`.
- Noto Serif and Cantarell are under the
  [SIL Open Font License](crates/app/assets/fonts/OFL.txt).
