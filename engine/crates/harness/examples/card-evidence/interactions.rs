//! Deliberately narrow, named postconditions on the cached definitions.
//! A case earns credit only for its subject, not for other cards in the fixture.
use crate::fixtures::{A, B, pay};
use card_db::forge::Library as Forge;
use card_model::{
    CardCatalog,
    ManaType::{self, *},
};
use engine_core::{GameConfig, layers::chars, testing::Scenario, turn::Step, zones::Zone::*};
use harness::script::Script;
use std::sync::Arc;

mod games;
mod mechanics;

pub struct Case {
    pub card: &'static str,
    pub label: &'static str,
    check: Check,
    name_stickers: bool,
    players: u8,
}

enum Check {
    Mana(ManaType, u32),
    Ritual,
    ExileForLife,
    Damage(i32),
    Wrath,
    Counter,
    Growth,
    Bounce,
    Destroy(i32),
    Return,
    Witness,
    Draw(i32),
    Play {
        helpers: &'static [&'static str],
        exercise: fn(Scenario, &str) -> Script,
    },
}

impl Case {
    const fn new(card: &'static str, label: &'static str, check: Check) -> Self {
        Self {
            card,
            label,
            check,
            name_stickers: false,
            players: 2,
        }
    }

    const fn with_players(mut self, players: u8) -> Self {
        self.players = players;
        self
    }

    const fn with_stickers(mut self) -> Self {
        self.name_stickers = true;
        self
    }

    const fn play(
        card: &'static str,
        label: &'static str,
        helpers: &'static [&'static str],
        exercise: fn(Scenario, &str) -> Script,
    ) -> Self {
        Self::new(card, label, Check::Play { helpers, exercise })
    }

    pub fn run(&self, lib: &Forge) -> Result<(), String> {
        const BEAR: &str = "Grizzly Bears";
        const ROCK: &str = "Manalith";
        const ANTHEM: &str = "Glorious Anthem";
        let helpers = match &self.check {
            Check::Play { helpers, .. } => *helpers,
            _ => &[],
        };
        let catalog = lib
            .catalog_for(
                &CardCatalog::default(),
                [
                    self.card,
                    BEAR,
                    ROCK,
                    ANTHEM,
                    "Shock",
                    "Forest",
                    "Walking Corpse",
                ]
                .into_iter()
                .chain(helpers.iter().copied()),
            )
            .map_err(|e| e.join(" | "))?;
        let mut cfg = GameConfig::commander(self.players);
        if self.name_stickers {
            let sheets: Vec<_> = lib.name_sticker_sheets.values().take(10).cloned().collect();
            if sheets.len() < 10 {
                return Err("need ten cached sticker sheets".into());
            }
            cfg.name_sticker_sheets.insert(A, sheets);
        }
        let mut s = Scenario::new(cfg, Arc::new(catalog), 741);
        for p in 0..self.players {
            s.library(engine_core::PlayerId(p), "Forest", 8);
        }
        let key = self.card;
        if let Check::Mana(mana, amount) = self.check {
            let id = s.card(A, Battlefield, key);
            let mut game = Script::new(s.build());
            game.tap(key, mana);
            assert!(game.st.object(id).tapped);
            let pool = game.st.player(A).mana_pool;
            assert_eq!(pool.total(), amount);
            assert_eq!(pool.amounts[mana.index()], amount);
            return game.st.check_invariants();
        }
        if !matches!(self.check, Check::Play { .. }) {
            s.card(A, Hand, key);
        }
        if matches!(self.check, Check::Ritual) {
            s.st.players[0].mana_pool.add(Black, 1);
        } else {
            for t in ManaType::ALL {
                s.st.players[0].mana_pool.add(t, 6);
            }
        }
        let game = match self.check {
            Check::Mana(..) => unreachable!(),
            Check::Play { exercise, .. } => {
                let game = exercise(s, key);
                assert!(game.st.stack.is_empty());
                assert_eq!(game.kind(), engine_core::ChoiceKind::Priority);
                return game.st.check_invariants();
            }
            Check::Ritual => {
                let mut game = Script::new(s.build());
                pay(game.cast(key)).pass_all();
                assert_eq!(game.st.player(A).mana_pool.total(), 3);
                assert_eq!(game.st.player(A).mana_pool.amounts[Black.index()], 3);
                game
            }
            Check::ExileForLife => {
                s.card(B, Battlefield, ANTHEM);
                let bear = s.card(B, Battlefield, BEAR);
                let mut game = Script::new(s.build());
                assert_eq!(chars(&game.st, bear).power, Some(3));
                pay(game.cast(key).target_object(bear)).pass_all();
                assert!(game.find(B, Exile, BEAR).is_some());
                assert_eq!(game.st.player(B).life, 43);
                game
            }
            Check::Damage(amount) => {
                let mut game = Script::new(s.build());
                pay(game.cast(key).target_player(B)).pass_all();
                assert_eq!(game.st.player(B).life, 40 - amount);
                game
            }
            Check::Wrath => {
                s.card(A, Battlefield, BEAR);
                s.card(B, Battlefield, "Walking Corpse");
                s.card(B, Battlefield, ROCK);
                let mut game = Script::new(s.build());
                pay(game.cast(key)).pass_all();
                assert!(game.find(A, Graveyard, BEAR).is_some());
                assert!(game.find(B, Graveyard, "Walking Corpse").is_some());
                assert!(game.find(B, Battlefield, ROCK).is_some());
                game
            }
            Check::Counter => {
                s.turn(B, Step::PrecombatMain);
                s.card(B, Hand, "Shock");
                s.st.players[1].mana_pool.add(Red, 1);
                let mut game = Script::new(s.build());
                pay(game.cast("Shock").target_player(A)).pass();
                pay(game.cast(key).target("Shock")).pass_all();
                assert!(game.find(B, Graveyard, "Shock").is_some());
                assert_eq!(game.st.player(A).life, 40);
                game
            }
            Check::Growth => {
                let id = s.card(A, Battlefield, BEAR);
                let mut game = Script::new(s.build());
                pay(game.cast(key).target_object(id)).pass_all();
                let after = chars(&game.st, id);
                assert_eq!((after.power, after.toughness), (Some(5), Some(5)));
                game
            }
            Check::Bounce => {
                let id = s.card(B, Battlefield, BEAR);
                let mut game = Script::new(s.build());
                pay(game.cast(key).target_object(id)).pass_all();
                assert!(game.find(B, Hand, BEAR).is_some());
                assert!(!game.st.objects.contains_key(&id));
                game
            }
            Check::Destroy(gain) => {
                let target = s.card(B, Battlefield, ROCK);
                let mut game = Script::new(s.build());
                pay(game.cast(key).target_object(target)).pass_all();
                assert!(game.find(B, Graveyard, ROCK).is_some());
                assert_eq!(game.st.player(B).life, 40 + gain);
                game
            }
            Check::Return | Check::Witness => {
                let target = s.card(A, Graveyard, ROCK);
                let mut game = Script::new(s.build());
                game.cast(key);
                if matches!(self.check, Check::Witness) {
                    pay(&mut game).pass_all();
                }
                pay(game.target_object(target)).pass_all();
                if matches!(self.check, Check::Witness) {
                    assert_eq!(game.kind(), engine_core::ChoiceKind::MayAbility);
                    game.pick("recover the target", |_, o| {
                        *o == engine_core::OptionDesc::Accept
                    });
                }
                assert!(game.find(A, Hand, ROCK).is_some());
                game
            }
            Check::Draw(loss) => {
                let mut game = Script::new(s.build());
                pay(game.cast(key)).pass_all();
                assert_eq!(game.st.zones.list(Hand, A).len(), 2);
                assert_eq!(game.st.zones.list(Library, A).len(), 6);
                assert_eq!(game.st.player(A).life, 40 - loss);
                game
            }
        };
        assert!(game.st.stack.is_empty());
        assert!(
            game.find(
                A,
                if matches!(self.check, Check::Witness) {
                    Battlefield
                } else {
                    Graveyard
                },
                key
            )
            .is_some()
        );
        game.st.check_invariants()
    }
}

use Check::*;
pub const CASES: &[Case] = &[
    Case::play(
        "Painter's Servant",
        "add a chosen color across zones and to an opposing spell on the stack",
        &[],
        mechanics::global_color,
    ),
    Case::play(
        "Plague of Vermin",
        "pay in different rounds and create both players' Rats together",
        &[],
        mechanics::life_rounds,
    ),
    Case::play(
        "Jace Reawakened",
        "deny each of the first three turns, then cast on the fourth turn",
        &["Island"],
        mechanics::first_turn_limit,
    ),
    Case::play(
        "Emergent Ultimatum",
        "have an opponent return one card, then cast the two other originals for free",
        &[],
        mechanics::search_return_cast,
    ),
    Case::play(
        "Sanctum Lurker",
        "retain an empowered token at zero loyalty or activate its granted ability",
        &[],
        mechanics::empower,
    ),
    Case::play(
        "Warp World",
        "count a stolen permanent for its owner across both shuffles and reveals",
        &[],
        mechanics::shuffle_owned,
    ),
    Case::play(
        "_____ Goblin",
        "take a name sticker and add red mana for its distinct vowels",
        &[],
        mechanics::sticker_mana,
    )
    .with_stickers(),
    Case::play(
        "_____ Bird Gets the Worm",
        "gain life for the distinct vowels in the placed sticker",
        &[],
        mechanics::sticker_life,
    )
    .with_stickers(),
    Case::play(
        "_____-o-saurus",
        "put a counter on this creature per distinct vowel in the sticker",
        &[],
        mechanics::sticker_counters,
    )
    .with_stickers(),
    Case::play(
        "Wizards of the _____",
        "look at one card per distinct vowel, take one and order the rest",
        &[],
        mechanics::sticker_look,
    )
    .with_stickers(),
    Case::play(
        "Psychic Paper",
        "choose unrelated name and type twice and restore the old host",
        &[],
        mechanics::badge,
    ),
    Case::play(
        "The Enigma Jewel",
        "craft with five materials and change the target of a copied tap ability",
        &["Prodigal Sorcerer"],
        mechanics::craft,
    ),
    Case::play(
        "Kaya the Inexorable",
        "grant a death trigger, return its bearer to hand and create a flying Spirit",
        &[],
        mechanics::kaya,
    ),
    Case::play(
        "Breath of Fury",
        "sacrifice the attacker, reattach the Aura and start another combat",
        &[],
        mechanics::fury,
    ),
    Case::play(
        "Marvo, Deep Operative",
        "clash with the defender, win and cast the new draw for free",
        &[],
        mechanics::clash,
    ),
    Case::play(
        "Killing Wave",
        "pay three life for one creature while the opponent sacrifices theirs",
        &[],
        mechanics::wave,
    ),
    Case::play(
        "Valki, God of Lies",
        "exile a creature from hand then become a copy for its mana value",
        &[],
        mechanics::valki,
    ),
    Case::play(
        "Fiery Gambit",
        "stop after the first won flip and deal only the first reward",
        &[],
        mechanics::gambit,
    ),
    Case::play(
        "Retribution of the Ancients",
        "spend counters from two creatures and remove a 2/2",
        &[],
        mechanics::retribution,
    ),
    Case::play(
        "Havengul Lich",
        "activate an opposing card’s tap ability before the creature spell resolves",
        &["Prodigal Sorcerer"],
        mechanics::lich,
    ),
    Case::play(
        "Vadrik, Astral Archmage",
        "reduce a draw spell’s generic cost using power after an anthem",
        &["Divination"],
        mechanics::vadrik,
    ),
    Case::play(
        "Chaos Defiler",
        "destroy the nominated nonland permanent and leave the land in play",
        &[],
        mechanics::defiler,
    ),
    Case::play(
        "Pir's Whim",
        "fetch a tapped land for the friend before the foe sacrifices an artifact",
        &[],
        mechanics::whim,
    ),
    Case::play(
        "Tranquil Frillback",
        "pay three times for one trigger, destroy, exile and gain four life",
        &[],
        mechanics::frillback,
    ),
    Case::play(
        "Hatchery Sliver",
        "replicate a second Sliver twice and resolve two tokens and one card",
        &["Galerider Sliver"],
        mechanics::hatchery,
    ),
    Case::play(
        "River Song's Diary",
        "exile a spell cast from hand after its damage resolves",
        &[],
        mechanics::diary,
    ),
    Case::play(
        "Lock and Load",
        "count exactly one earlier spell and draw twice",
        &[],
        mechanics::load,
    ),
    Case::play(
        "Needle Drop",
        "target a damaged player and draw after dealing the extra point",
        &[],
        mechanics::needle,
    ),
    Case::play(
        "The Celestus",
        "establish day, change to night, gain life and loot",
        &[],
        games::celestus,
    ),
    Case::play(
        "Sunstreak Phoenix",
        "pay to return from the graveyard tapped at nightfall",
        &["Mountain", "Island"],
        games::phoenix,
    ),
    Case::play(
        "Brimstone Vandal",
        "each opponent loses one life when day becomes night",
        &[],
        games::vandal,
    ),
    Case::play(
        "Firmament Sage",
        "draw exactly one card when day becomes night",
        &[],
        games::sage,
    ),
    Case::play(
        "Kamahl's Druidic Vow",
        "privately choose a land and a legend within X, then order the rest",
        &["Isamaru, Hound of Konda", "Torsten, Founder of Benalia"],
        games::vow,
    ),
    Case::play(
        "Hit It!",
        "reveal five, put one land onto the battlefield tapped and order four",
        &[],
        games::hit_it,
    ),
    Case::play(
        "Torsten, Founder of Benalia",
        "reveal seven and put a chosen creature and land into hand",
        &[],
        games::torsten,
    ),
    Case::play(
        "Kinetic Ooze",
        "destroy an artifact, draw and double another creature’s counters at X = 10",
        &[],
        games::ooze,
    ),
    Case::play(
        "Clement, the Worrywort",
        "return a less expensive creature on entry",
        &[],
        games::clement,
    ),
    Case::play(
        "Krile Baldesion",
        "recover a matching creature before the triggering spell resolves",
        &["Llanowar Elves"],
        games::krile,
    ),
    Case::play(
        "Soul Partition",
        "pay two extra to recast an exiled opponent’s creature",
        &["Spectral Sailor"],
        games::partition,
    ),
    Case::play(
        "Cosmic Rebirth",
        "put a cheap permanent onto the battlefield and gain three life",
        &[],
        games::rebirth,
    ),
    Case::new("Sol Ring", "tap for two colorless", Mana(Colorless, 2)),
    Case::new("Llanowar Elves", "tap for green", Mana(Green, 1)),
    Case::new("Fyndhorn Elves", "tap for green", Mana(Green, 1)),
    Case::new("Elvish Mystic", "tap for green", Mana(Green, 1)),
    Case::new("Birds of Paradise", "tap for red", Mana(Red, 1)),
    Case::new("Forest", "tap for green", Mana(Green, 1)),
    Case::new("Island", "tap for blue", Mana(Blue, 1)),
    Case::new("Swamp", "tap for black", Mana(Black, 1)),
    Case::new("Mountain", "tap for red", Mana(Red, 1)),
    Case::new("Plains", "tap for white", Mana(White, 1)),
    Case::new(
        "Dark Ritual",
        "spend one black and finish with three",
        Ritual,
    ),
    Case::new(
        "Swords to Plowshares",
        "exile a boosted creature and gain life from its modified power",
        ExileForLife,
    ),
    Case::new(
        "Lightning Bolt",
        "deal three damage to the target player",
        Damage(3),
    ),
    Case::new("Shock", "deal two damage to the target player", Damage(2)),
    Case::new(
        "Wrath of God",
        "destroy both players' creatures but leave their mana rock",
        Wrath,
    ),
    Case::new(
        "Damnation",
        "destroy both players' creatures but leave their mana rock",
        Wrath,
    ),
    Case::new(
        "Day of Judgment",
        "destroy both players' creatures but leave their mana rock",
        Wrath,
    ),
    Case::new("Counterspell", "counter an incoming damage spell", Counter),
    Case::new("Negate", "counter a noncreature damage spell", Counter),
    Case::new(
        "Dovin's Veto",
        "counter a noncreature damage spell",
        Counter,
    ),
    Case::new("Giant Growth", "boost a 2/2 to 5/5", Growth),
    Case::new("Unsummon", "return a creature to its owner's hand", Bounce),
    Case::new("Disenchant", "destroy an opposing artifact", Destroy(0)),
    Case::new("Naturalize", "destroy an opposing artifact", Destroy(0)),
    Case::new(
        "Nature's Claim",
        "destroy an artifact and give its controller four life",
        Destroy(4),
    ),
    Case::new(
        "Regrowth",
        "return an artifact from the graveyard to hand",
        Return,
    ),
    Case::new(
        "Eternal Witness",
        "recover an artifact with the entry trigger",
        Witness,
    ),
    Case::play(
        "Oversimplify",
        "double both Fractals and counters for one player only",
        &["Doubling Season", "Centaur Courser"],
        mechanics::power_tokens,
    ),
    Case::play(
        "Liliana's Talent",
        "spend the last loyalty and still return creatures from both graveyards",
        &["Karn Liberated"],
        mechanics::loyalty_aura,
    ),
    Case::play(
        "Karn Liberated",
        "restart after paying the last loyalty, keep the exiled commander and reset damage",
        &["Isamaru, Hound of Konda"],
        mechanics::restart,
    ),
    Case::play(
        "Havoc Eater",
        "goad a creature and double the power reward",
        &["Doubling Season"],
        mechanics::goad_and_grow,
    ),
    Case::play(
        "Waltz of Rage",
        "watch only friendly deaths and cast the card exiled by the trigger",
        &["Centaur Courser"],
        mechanics::damage_and_play,
    ),
    Case::play(
        "Haakon, Stromgald Scourge",
        "cast from the graveyard, grant another Knight a cast and lose life on death",
        &["Black Knight", "Murder"],
        mechanics::graveyard_knights,
    ),
    Case::play(
        "Game of Chaos",
        "let each flip winner decide whether to double the stakes",
        &[],
        mechanics::double_stakes,
    ),
    Case::play(
        "Mob Verdict",
        "reveal secret votes together before damaging an opponent and drawing",
        &[],
        mechanics::verdict,
    ),
    Case::play(
        "Split Decision",
        "copy an instant on a tied ballot and change the copy's target",
        &[],
        mechanics::split_vote,
    ),
    Case::play(
        "Jace, Architect of Thought",
        "compare libraries and cast both finds after the source leaves",
        &[],
        mechanics::library_group,
    ),
    Case::play(
        "Sphinx of Uthuun",
        "split five revealed cards on entry and keep the chosen pile",
        &[],
        mechanics::split_on_entry,
    ),
    Case::play(
        "Dog Umbra",
        "replace lethal damage destruction and clear the enchanted creature's damage",
        &[],
        mechanics::protect_host,
    ),
    Case::play(
        "Scriv, the Obligator",
        "create a Contract on attack and charge its host for attacking the Aura's controller",
        &[],
        mechanics::attach_when_attacking,
    ),
    Case::play(
        "Barbara Wright",
        "start The Birth of Meletis on its last chapter, gain life and sacrifice it",
        &["The Birth of Meletis"],
        mechanics::choose_last_chapter,
    ),
    Case::play(
        "Curse of Unbinding",
        "take the enchanted player's first creature before they order the remaining cards",
        &[],
        mechanics::take_revealed_creature,
    ),
    Case::play(
        "Ardenn, Intrepid Archaeologist",
        "move Curse of Unbinding to the other player and keep control",
        &["Curse of Unbinding"],
        mechanics::move_curse,
    ),
    Case::play(
        "Dirgur Focusmage",
        "cast Braingeyser for three from hand, then cast the prepared copy without preparing again",
        &["Braingeyser"],
        mechanics::prepare_from_hand,
    ),
    Case::play(
        "Asylum Visitor",
        "draw and lose life on an opponent's empty-handed upkeep despite holding a card",
        &[],
        mechanics::empty_upkeep,
    ),
    Case::play(
        "Fevered Visions",
        "count the card drawn at the end step toward the damage threshold",
        &[],
        mechanics::hand_after_draw,
    ),
    Case::play(
        "Ayara, Widow of the Realm",
        "sacrifice Manalith, transform, return the artifact and exile it at the end step",
        &[],
        mechanics::furnace_return,
    ),
    Case::play(
        "Vraska, Soul of Stone",
        "cast Manalith, create a vigilant 1/1 Treasure creature and check its tap restriction",
        &[],
        mechanics::treasure_creature,
    ),
    Case::play(
        "The Mimeoplasm",
        "exile two cards from different graveyards and copy Llanowar Elves with two counters",
        &["Llanowar Elves"],
        mechanics::paid_copy,
    ),
    Case::play(
        "Spectra Ward",
        "keep an opponent's Pacifism attached and prevent a second one from targeting",
        &["Pacifism"],
        mechanics::all_auras,
    ),
    Case::play(
        "Pledge of Loyalty",
        "grant protection using the Aura controller's colors and shed Pacifism",
        &["Pacifism"],
        mechanics::aura_colors,
    ),
    Case::play(
        "Dragon Broodmother",
        "on an opponent's upkeep sacrifice the bear for a flying 3/3 Dragon token",
        &[],
        mechanics::devouring_token,
    ),
    Case::play(
        "The Girl in the Fireplace",
        "create a Noble with three time counters and prevent damage from Shock",
        &[],
        mechanics::vanishing_token,
    ),
    Case::play(
        "Desert Were-Worm",
        "attack for twelve, untap and attack again without a second trigger",
        &["Mountain"],
        mechanics::first_power_attack,
    ),
    Case::play(
        "Altar of the Wretched",
        "sacrifice a 3/3, draw and mill three, then craft a flying vigilant 6/6",
        &["Serra Angel"],
        mechanics::printed_craft,
    ),
    Case::play(
        "Éowyn, Lady of Rohan",
        "equip a bear with no mana and grant it both combat keywords",
        &["Bonesplitter"],
        mechanics::equip_for_combat,
    ),
    Case::play(
        "Attempted Murder",
        "count -1/-1 counters and flying Birds against the three rolled faces",
        &["Wall of Frost"],
        mechanics::tally_target,
    ),
    Case::play(
        "Jon Irenicus, Shattered One",
        "give away a bear and draw when it attacks the third player",
        &[],
        mechanics::goaded_gift,
    )
    .with_players(3),
    Case::play(
        "Intellect Devourer",
        "keep both selections private, play one card and return only the other",
        &["Unsummon"],
        mechanics::private_exile,
    )
    .with_players(3),
    Case::play(
        "Hive Mind",
        "copy Shock for three players in turn order and resolve the copies in reverse",
        &[],
        mechanics::copy_except_caster,
    )
    .with_players(4),
    Case::play(
        "Davros, Dalek Creator",
        "create one Dalek for two opponents and resolve a draw before a private discard",
        &["Lightning Bolt"],
        mechanics::villainous_after_loss,
    )
    .with_players(3),
    Case::play(
        "Danse Macabre",
        "add only your sacrificed creature’s toughness and return two from the new graveyard cards",
        &[],
        mechanics::sacrifice_roll,
    ),
    Case::new("Divination", "draw two cards", Draw(0)),
    Case::new(
        "Night's Whisper",
        "draw two cards and lose two life",
        Draw(2),
    ),
];
