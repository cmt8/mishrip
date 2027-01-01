# mishrip

Rip open Magic booster packs from across the game's history, on the desktop, in a browser or on
an Android phone. Packs are filled from print sheets and published odds, and their cards lie in
the order of real packs. The cards, with their pictures from [Scryfall](https://scryfall.com),
are thin slabs in 3D that you can turn in the light, and every kind of foil shines in its own
way. The wrapper crackles and tears, and each card says what it is worth today.

There are 77 so far, sorted by decade on the shelf:

| Years | Packs |
| --- | --- |
| 1993 to 1994 | Limited Edition Alpha and Beta, Unlimited Edition, Arabian Nights, Antiquities, Revised Edition, Legends, The Dark, Fallen Empires |
| 1995 to 1999 | Fourth Edition, Ice Age, Mirage, Tempest, Urza's Saga, Urza's Legacy (the first with foils), Classic Sixth Edition, Urza's Destiny, Mercadian Masques |
| 2000 to 2009 | Invasion, Planeshift, Apocalypse, Lorwyn (the first with planeswalkers), Zendikar |
| 2010 to 2013 | Worldwake, Rise of the Eldrazi, Scars of Mirrodin, New Phyrexia, Dark Ascension (with double-faced cards), Return to Ravnica, Modern Masters |
| 2014 to 2017 | Khans of Tarkir, Shadows over Innistrad, Eternal Masters, Eldritch Moon, Aether Revolt, Hour of Devastation, Ixalan |
| 2018 to 2019 | Dominaria, Ultimate Masters, War of the Spark (a planeswalker in every pack), Throne of Eldraine collector booster (the first of its kind) |
| 2020 to 2022 | Ikoria, Double Masters, Commander Legends, Time Spiral Remastered, Strixhaven, Modern Horizons 2, Kamigawa: Neon Dynasty |
| 2023 | Collector boosters of Phyrexia: All Will Be One, March of the Machine, The Lord of the Rings (with the one and only One Ring), Wilds of Eldraine and The Lost Caverns of Ixalan, and the special edition of The Lord of the Rings for the holidays |
| 2024 | Collector boosters of Ravnica Remastered, Murders at Karlov Manor (and its play booster, the first of its kind), Outlaws of Thunder Junction, Modern Horizons 3, Assassin's Creed, Bloomburrow, Duskmourn and Foundations |
| 2025 | Collector boosters of Innistrad Remastered, Aetherdrift, Tarkir: Dragonstorm, Final Fantasy, Edge of Eternities, Marvel's Spider-Man and Avatar: The Last Airbender |
| 2026 | Collector boosters of Lorwyn Eclipsed, Teenage Mutant Ninja Turtles, Secrets of Strixhaven, Marvel Super Heroes, The Hobbit, Reality Fracture and Star Trek |

## Run it

On the desktop:

```sh
cargo run --release
```

On Linux, the sound needs pkg-config and the files for building with ALSA: `alsa-lib` on Arch,
`alsa-lib-devel` on Fedora, `libasound2-dev` on Debian and Ubuntu.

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

On an Android phone:

```sh
rustup target add aarch64-linux-android
crates/android/build.sh
```

This makes `target/android/mishrip.apk`, for Android 8 and later. It needs a JDK, version 17 or
later, and the Android SDK with its NDK, which you get with
[Android Studio](https://developer.android.com/studio). The script says so if something is
missing. Copy the file to your phone and open it there, or plug the phone in and run
`adb install -r target/android/mishrip.apk`. Android first asks whether you trust apps that do
not come from its store. The back gesture does what Esc does on a keyboard, and leaves the app
from the shelf.

The app is signed with the debug key of your computer. A phone only takes an update that is
signed with the same key as before, so give one of your own in `MISHRIP_KEYSTORE` if you want to
pass the app on.

On GrapheneOS, an app may only feel how you tilt the phone if you allow it the sensors. mishrip
asks for them once you have held a finger on the screen while looking at a card. If you said
no, turn on "Tilt to shine" behind the small "i" at the top of the shelf to be asked again.
Its browser, Vanadium, keeps the sensors from all websites until you allow them in the
settings of the site.

Cards and packs need OpenGL 3.1 or WebGL 2 to be drawn in 3D. Where that is missing they
stay flat, and everything else works as usual.

To open the same packs again, give a seed: `cargo run --release -- --seed 61`, or `?seed=61`
in the browser.

**Oracle mode** is for trying out what hardly ever happens. Turn it on behind the small "i" at the
top of the shelf, and each pack is one that is known to hold a great card: every kind of
serialized card and special foil that its set has, and the most expensive ones. "Open another"
goes on to the next of them. The closed pack shows the verified pull, finish and position.
Gold-stamped art cards are identified separately from hand-signed foils. A violet eye marks
the slot, and the same card has a violet outline when you spread out the pack. The sign at
the top shows the seed while Oracle mode is on.

Serialized cards use the lossless scan of the same printing when available, with the
smaller display scan as a fallback. The number is stamped on the front. Double rainbow
foil has two smooth bands of colour. Outlaws of Thunder Junction has separate effects for
the textured Breaking News sheet and the raised vault frames of The Big Score.

**Your collection** holds the cards that you save by hand, and no others. It shows what they are
worth today, and marks those from oracle mode with an eye. Pressing the bookmark of a saved card
again takes it out. All of it stays on your own device: on Linux in `~/.config/mishrip/collection`,
and in a browser in what that keeps for the website.

| To | Do this |
| --- | --- |
| tear a pack open | drag across its top, tap it, or press Space |
| see the next card | click the card, or press Space or → |
| look back at a card | slide a finger along the row below, click it there, or press ← |
| let a card catch the light | move the mouse over it; on a phone, hold anywhere on the screen and tilt the phone |
| look at it from all sides | drag anywhere on the mat, flick or press F to turn it over |
| spread out the whole pack | press "All cards", or Esc |
| go back to the shelf | press "Other packs" or the logo, or Esc again |
| save a card | press the bookmark next to its price; the one above the shelf leads to all saved cards |
| see the odds | hold the mouse over a small "i"; click or tap it for the notes and sources |
| turn the sound off or on | press the loudspeaker, or M |

The "i" at the top of the shelf explains this in the game itself.

The row at the bottom is the whole pack, with a place for every card. The place of the one in
your hand is lit, and those worth waiting for have a sign. Tap one, or hold the mouse over it, to
read what to expect there.

| Sign | Slot |
| --- | --- |
| ★ | the headliner: the scarcest cards of the set turn up here |
| ◆ | always rare, or better |
| ◇ | maybe rare: now and then |
| ◉ | the token |

## Where the prices come from

Scryfall knows what most cards sell for. mishrip shows its price for exactly the printing and
finish that you hold: in dollars, or in euros where it only has those. An open pack adds up what
is in it, next to what it cost when it was new. Only the cards of the packs that you open and
those in your collection are asked for, all in one go, and the answer is kept for a day.

Some cards have no price, mostly those with a serial number. Then mishrip says so, instead of
taking the price of another version.

A rare card that is worth at least $20, and more than the pack cost, is a great find: beams of
light come out from under it, and bells ring. Without a price, the scarcest cards of the set do
that.

## Where the odds come from

The small "i" next to a pack or a price shows the exact chances for every slot. Click it for what
is special about a pack, which of its numbers are estimates, and links to the sources.

**Print sheets.** The commons in a pack are not a random handful. Cards came off their sheets
in order, so neighbours on a sheet end up together in the pack.
[The Collation Project](https://www.lethe.xyz/mtg/collation/index.html) worked out from uncut
sheets and opened packs which cards those are, and mishrip follows it from Alpha up to
Murders at Karlov Manor.

- Until 1995, strips of a few cards were cut from sheets of 11 × 11. Alpha, Beta and Unlimited
  have basic lands on all three sheets, which is why one Alpha pack in 24 has an Island where
  its rare should be. Arabian Nights, Antiquities, The Dark and Fallen Empires have only two
  sheets. What counts as rare today is simply on the uncommon sheet less often. Two of the
  eleven Deserts of Arabian Nights have a light spot in the picture, the "mirage", so one pack in
  ten holds one.
- Later packs mostly take a few neighbours each from two to four long runs of commons. Packs
  of Urza's Destiny and Planeshift are the ones printed in Belgium, which still came from
  strips. So did those of Mercadian Masques, wherever they were printed.

**Foils** are in packs since Urza's Legacy in 1999. Wizards advertised one foil in 100 cards
then, one in 56 for Lorwyn, and one in 67 from Zendikar to War of the Spark. Since Ikoria there
is one in every third pack. A foil takes the place of an ordinary card. Masters sets, Commander
Legends and play boosters have one in every pack, and Double Masters has two.

**Boosters since 2019** use the percentages that Wizards published, wherever it did. The first
collector booster, that of Throne of Eldraine, came without any, so its rates are those counted
in opened packs. For March of the Machine and Outlaws of Thunder Junction, Wizards published only
a few, and the rest are estimates. Within a slot, a rare is usually twice as likely as a mythic,
and a card with two special versions has each of them
[half as often](https://magic.wizards.com/en/news/feature/collecting-modern-horizons-3). That
reproduces the published figures.

**The order of the cards** is that of real packs, as The Collation Project describes it for
most of them and as videos of opened packs show it for the collector boosters since 2023. Not
every pack keeps the best for last:

| Pack | From the first card to the last |
| --- | --- |
| Alpha, Beta, Tempest, Urza's Legacy | commons, uncommons, rare |
| Unlimited, Revised, Fourth Edition, Ice Age, Urza's Destiny, Mercadian Masques, Planeshift | uncommons, rare, commons |
| Legends | the same, but in some packs the rare comes first |
| Arabian Nights, Antiquities, Fallen Empires | uncommons, commons; in some packs the other way round |
| The Dark | uncommons, commons |
| Mirage, Urza's Saga, Sixth Edition | commons, rare, uncommons |
| Invasion, Apocalypse | commons, uncommons, rare, and a foil at the very back |
| Lorwyn | commons, uncommons, token, rare, and a foil at the very back |
| Zendikar, Worldwake, Rise of the Eldrazi, Scars of Mirrodin, New Phyrexia | commons, uncommons, rare, token, land, and a foil at the very back |
| Dark Ascension | commons, uncommons, rare, token, checklist and double-faced card, and a foil at the very back |
| Return to Ravnica, Khans of Tarkir, Aether Revolt, Hour of Devastation, Ixalan, War of the Spark, Ikoria | commons, uncommons, rare, foil if there is one, land, token |
| Dominaria | the same, with the legendary creature between the foil and the land |
| Shadows over Innistrad, Eldritch Moon | commons, uncommons, rare, double-faced card, foil if there is one, land or checklist, token |
| Modern Masters, Eternal Masters | commons, uncommons, rare, foil, token |
| Double Masters | commons, uncommons, two rares, two foils, token |
| Ultimate Masters | token, foil, rare, uncommons, commons |
| Commander Legends | commons, uncommons, rare, two legends, foil, token |
| Time Spiral Remastered | commons, uncommons, rare, timeshifted card, foil if there is one, token |
| Strixhaven | commons, lesson, uncommons, rare, Mystical Archive card, foil if there is one, token |
| Modern Horizons 2 | commons, uncommons, reprint, rare, foil if there is one, token |
| Kamigawa: Neon Dynasty | commons, saga, uncommons, rare, foil if there is one, land, token |
| Murders at Karlov Manor play booster | token or art card, land, foil, rare, uncommons, commons |
| Throne of Eldraine collector booster | foil commons and uncommons, special frames, extra card, extended-art rare, foil rare, token |
| Collector boosters of All Will Be One, Wilds of Eldraine, Ravnica Remastered, Murders at Karlov Manor, Outlaws of Thunder Junction, Bloomburrow, Foundations, Innistrad Remastered, Aetherdrift, Tarkir: Dragonstorm, Final Fantasy, Avatar | token, the best cards, land, uncommons, commons |
| the other collector boosters | commons, uncommons, land, the best cards, token or art card |

Some of it is not known for certain:

- Wizards says how many copies there are of each serialized card, mostly 500, but hardly ever how
  many packs have one. Only for Ravnica Remastered it does: 1 in 100. Otherwise mishrip divides by
  [MTGPrice's estimates](https://blog.mtgprice.com/2026/10/09/the-six-million-pack-question-and-some-potential-answers/)
  of how many packs exist. That gives 1 pack in 94 for March of the Machine, but 1 in 5,600 for
  Modern Horizons 3, and 1 in 9,400 to 1 in 12,000 since 2025. One of the 77 golden chocobos is
  in 1 pack in 65,000, and the only One Ring in 1 in 3.4 million. The odds of facet foils, the
  gleaming gold Smaug and the signed Star Trek cards come from their number of copies in the same
  way.
- How scarce other showpieces are, Wizards does not say. Sothera in singularity foil is set to 1
  in 2,000 packs, which is MTGPrice's guess. For the two Infinity Stones, the raised foils of
  Thunder Junction and Avatar, Kevin Eastman's Turtles, the emblems of Jurassic World, the
  coloured chocobos and neon ink cards, mishrip goes by what the published percentages leave free,
  by prices, and by how often these cards are sold. Some of that could be off by a factor of three.
- That a foil-etched legend is in 1 pack of Commander Legends in 15 is a guess as well.
- Wizards' list for the best foil in a Star Trek pack only adds up to 96%. Foil borderless lands
  are missing from it, so they fill the gap here.
- Strips from the old sheets are mostly two to five cards deep. Every depth is taken to be
  equally likely.
- Alpha's common sheet was reconstructed from opened packs. Its uncommon and rare sheets are
  Beta's, adjusted for the cards Alpha lacks.
- A few Unlimited packs are said to begin with the rare. None of 23 packs opened on video did,
  so 1 in 12 is a guess. Of as many Arabian Nights packs, 3 began with the commons. For
  Antiquities, Legends and Fallen Empires it is not known how many packs had which order, so it
  is half and half.
- In Mirage, Tempest, Urza's Saga and Invasion, not all packs have the same number of commons
  from each run. How often which mix turned up is a rough estimate.
- From 1999 to 2001, 1 pack in 12 has a foil common, 1 in 20 a foil uncommon and 1 in 40 a foil
  rare. Players passed these figures on at the time, but nobody says where they come from. From
  Lorwyn to Neon Dynasty, how the foils divide into commons, uncommons and rares is mostly an
  estimate.
- Mercadian Masques has foil basic lands in place of some of the foil commons. How many is not
  known, so each land is as likely as each common.
- Revised is listed at $2.95 on a fan site from 2000, but that is what packs cost after the
  price increase of 1995. Here it is $2.45, like Unlimited before it.
- Except for Throne of Eldraine, the sheets of collector boosters are treated as shuffled, and
  all token faces as equally likely. Only Reality Fracture's echoed pairs are known to stay
  together.

And some of it looks different from the real thing:

- The foils are modelled on photos and videos of real cards. Colours and the kind of pattern
  follow those, but where exactly a shard, a planet or a scale sits is made up, and for most
  foils different in every pack.
- In real packs of Alpha, Beta and some of Arabian Nights, the cards face the back of the
  wrapper. Here they always face you.
- Foils in the old frame have a shooting star in the lower left corner. Scryfall's pictures
  do not show it, so it is missing here.
- Scryfall has one picture of each art card. Often that is the signed one, so an ordinary art
  card can show a signature.
- Japanese ghostfire cards in halo foil are shown in English, for lack of a picture.
- Seven Star Trek cards are signed by the actors. In Scryfall's pictures the panel for it is
  empty, and it stays so here, because mishrip does not imitate anybody's signature.
- Tokens and art cards have the usual Magic back. Real tokens have another token or an
  advertisement there, and art cards the name of the artist. In Innistrad Remastered, Hanweir
  Garrison and Hanweir Battlements have it too, though each should show half of the town they
  turn into.
- Cards that only hold rules, tips or advertisements are left out.

## Where the sounds come from

There are no recordings in here: mishrip makes every sound itself when it starts, and none is
heard twice in quite the same way. Film crackles because its creases snap over one by one, very
many of them faintly and a few loudly, as
[somebody measured on crumpled sheets](https://arxiv.org/abs/1606.01678). So a slow tear is a
string of single clicks and a quick one a rip, and when your hand rests, so does the sound. Two low
notes tell of a rare card, and bells of a great find.

## Add a pack

1. Describe it in `products/`. A product has slots, listed in the order in which their cards
   lie in the pack, and sheets that the slots draw from. There are three kinds of sheets:

   | Key | What it holds | See |
   | --- | --- | --- |
   | `groups` | cards in no particular order, some more often than others | `sos-collector.toml` |
   | `run` | cards that go into the packs one after the other | `rtr.toml` |
   | `striped` | a printed sheet that is cut into strips | `lea.toml` |

   All of them are lists of Scryfall's collector numbers. With `expect`, the fetching step
   fails if Scryfall lists a different number of cards than you think. Some packs need more:

   | Key | What it is for | See |
   | --- | --- | --- |
   | `splits` | how many cards of a slot come from which sheet | `rtr.toml` |
   | `behind` | cards that lie elsewhere than the rest of their slot, such as a foil in place of a common | `apc.toml` |
   | `slot` | cards that depend on the rest of their slot, but belong to another one, such as a land that is only there if something else is missing | `soi.toml` |
   | `orders` | packs that do not all have the same order | `arn.toml` |
   | `pairs` | cards that come in pairs | `fra-collector.toml` |
   | `language` | cards in another language | `eoe-collector.toml` |
   | `treatments` | what to call special versions on a `run` | `mh2-draft.toml` |
   | `misprints` | cards that look different in one place of the sheet | `arn.toml` |

   With `oracle`, name some good cards for oracle mode. The fetching step then looks for a pack
   that has each of them.

2. Save a picture of the closed pack in `crates/app/assets/packs/`: WebP, 784 × 1400, with the
   pack 1376 pixels high in the middle and nothing around it. Make a tiny copy of it, which takes
   its place while it loads, for example with ImageMagick:
   `magick packs/abc.webp -resize 98x175! -quality 72 small-packs/abc.webp`. Add its name to
   `pictures!` in `crates/app/src/wrapper.rs`. That builds both into the desktop version. In a
   browser, the large pictures are files next to the page and only load when their packs come
   into view.
3. Run `cargo run -p mishrip-fetch`. It looks the cards up on Scryfall and writes `data/*.json`.
   With `-- oracle` after it, it only looks for the packs of oracle mode again. An update of
   `rand` can make that necessary, and the tests tell you.
4. Add the new file to `catalog()` in `crates/core/src/lib.rs`, in the order of release.

A finish that no other set has yet also goes into `Finish` in `crates/core/src/product.rs`,
and how it reflects light into a small shader in `crates/app/src/shaders/films/`.

`cargo test --workspace` then clicks through the pack at several window sizes, and opens it
150,000 times to check that the cards agree with the calculated odds.

| Crate | What it does |
| --- | --- |
| `crates/core` | products, sheets, and opening a pack |
| `crates/fetch` | turns `products/*.toml` into `data/*.json` |
| `crates/app` | the app itself, made with [egui](https://github.com/emilk/egui) |
| `crates/android` | what is different on a phone, and the script that builds the app for it |

## Rules engine

The [APNAP engine](engine/README.md) lives in its own Cargo workspace under `engine/`.
Its headless example uses real booster pulls in a seeded match and reports card support
for Commander Legends. The commands above build the pack opener independently of the
engine and its external data.

## Rules to keep to

[Wizards' Fan Content Policy](https://company.wizards.com/en/legal/fancontentpolicy) allows
this as long as it stays free, shows the notice below, and does not turn into another game.
Logos that are part of Wizards' artwork must be left in.

The policy speaks only for what belongs to Wizards, and asks to respect what belongs to others.
Nine sets were made with other brands: The Lord of the Rings, Assassin's Creed, Final Fantasy,
Marvel's Spider-Man, Marvel Super Heroes, Avatar: The Last Airbender, Teenage Mutant Ninja
Turtles, The Hobbit and Star Trek. The Lost Caverns of Ixalan has some cards of Jurassic World.
They are here because they are Magic sets like any other, not because the policy allows it. Keep
that in mind before you publish mishrip somewhere. To leave a set out, delete its line in
`catalog()` in `crates/core/src/lib.rs`.

[Scryfall](https://scryfall.com/docs/api/images) asks that card pictures are not distorted,
recoloured or covered, and that the artist and copyright line stays visible. So the picture
itself is not changed: a card that nobody touches lies flat in its own colours, with a glimmer
at most if it is a foil. Only in the hand does it tilt and reflect light, as a real one would, and
the reflections are faint over that line.

There are three small exceptions, where Scryfall has one picture for cards that are not alike:

- Between the code of the set and the language, real foils have a star where other cards have a
  dot. Scryfall nearly always shows the dot, so on foils mishrip puts a star in its place.
- Serialized cards have a plate with their number, on which Scryfall's pictures show "XXX" or the
  number of a single copy. There mishrip stamps the number of the card that you pulled.
- As Scryfall has no picture of the mirage Desert, mishrip adds the light spot to that of the
  plain one.

The artist and the copyright stay as they are.

## License

The project code is licensed under [GPL-3.0-or-later](LICENSE). Third-party data,
artwork, fonts and other assets keep their respective licenses and notices.

## Credits

mishrip is unofficial Fan Content permitted under the Fan Content Policy. Not
approved/endorsed by Wizards. Portions of the materials used are property of Wizards of the
Coast. ©Wizards of the Coast LLC.

- The Lord of the Rings and The Hobbit belong to Middle-earth Enterprises, Assassin's Creed to
  Ubisoft, Jurassic World to Universal and Amblin, Final Fantasy to Square Enix, Spider-Man and
  the other heroes to Marvel, Avatar and the Turtles to Viacom, and Star Trek to CBS. None of
  them has anything to do with mishrip.
- Card data and pictures come from Scryfall, which does not endorse mishrip.
- The wrappers since Lorwyn are Wizards' own product pictures. When you hold a pack, mishrip
  names who painted its front, unless nobody seems to have said who did.
- Those from 1995 to 2001, except Urza's Saga and Mercadian Masques, are scans of real packs
  from the [MTG Wiki](https://mtg.wiki/page/Category:Magic_booster_images), cut out and cleaned
  up. Its user Hunter uploaded them, except for Fourth Edition, Mirage and Tempest, where the
  wiki no longer says who did. They stay under its licence,
  [CC BY-NC-SA 4.0](https://creativecommons.org/licenses/by-nc-sa/4.0/).
- No scan of an Urza's Saga pack turned up that is free to use, so its wrapper is redrawn after
  photos of real ones. The logo, the badge, the foil and the letters of "Urza's" come from
  Hunter's scans of Urza's Legacy and Urza's Destiny, so this picture stays under the same
  licence. The painting is Phyrexian Colossus by Mark Tedin, from Scryfall's pictures of the
  card.
- Of Mercadian Masques, the wiki only has a small
  [picture](https://mtg.wiki/page/File:MMQ_booster.jpg), so its wrapper is redrawn after that,
  letters included. The logo, the badge, the frame and the foil come from Hunter's scans of
  Planeshift and Invasion, and the light on the foil from Tempest. It stays under the same licence
  too. The painting is Saprazzan Legate by Andrew Goldhawk, from Scryfall's picture of the card.
- Those from 1993 and 1994 are redrawings of Wizards' designs, traced from photos of real
  packs. Alpha and Beta came in the same wrapper. To use a scan instead, replace the picture in
  `crates/app/assets/packs/` and its tiny copy in `crates/app/assets/small-packs/`.
- Noto Serif, Noto Sans Symbols 2 and Cantarell are under the
  [SIL Open Font License](crates/app/assets/fonts/OFL.txt). So is
  [Montserrat](https://github.com/JulietaUla/Montserrat), with which the numbers on serialized
  cards are drawn.
