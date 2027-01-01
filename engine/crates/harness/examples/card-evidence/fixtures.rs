//! Construct small catalogs from the cache. Choose positions by game context,
//! never by EDHREC rank, which changes with the bulk data.
use card_db::forge::Library;
use card_model::{CardCatalog, ManaType};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::script::Script;
use std::sync::Arc;

pub const A: PlayerId = PlayerId(0);
pub const B: PlayerId = PlayerId(1);
const LANDS: &[&str] = &["Forest", "Plains", "Swamp", "Mountain", "Island", "Wastes"];
const CREATURES: &[&str] = &[
    "Grizzly Bears",
    "Walking Corpse",
    "Ornithopter",
    "Vampire Noble",
    "Savannah Lions",
    "Llanowar Elves",
    "Merfolk of the Pearl Trident",
    "Canyon Minotaur",
];
const OTHER: &[&str] = &["Manalith", "Darksteel Citadel", "Glorious Anthem"];
const GRAVE: &[&str] = &[
    "Forest",
    "Manalith",
    "Grizzly Bears",
    "Walking Corpse",
    "Glorious Anthem",
    "Naturalize",
    "Shock",
    "Llanowar Elves",
    "Ornithopter",
];
const LEGEND: &str = "Isamaru, Hound of Konda";
const SUPPORT: &[&str] = &[
    LEGEND,
    "Rhox War Monk",
    "Serra Angel",
    "Divination",
    "Evolving Wilds",
    "Holy Strength",
    "Raise the Alarm",
    "Fire Elemental",
    "Goblin Piker",
    "Bonesplitter",
    "Snow-Covered Forest",
    "Opt",
];

/// Pay all ordinary costs in the fixture, including allocations of floating mana.
pub fn pay(game: &mut Script) -> &mut Script {
    game.pay();
    if let Some(d) = &game.next
        && d.kind == ChoiceKind::PayMana
        && let Primitive::Allocate { total, per_max, .. } = &d.prim
    {
        let mut left = *total;
        let units = per_max
            .iter()
            .map(|&max| {
                let spent = left.min(max);
                left -= spent;
                spent
            })
            .collect();
        game.respond(Response::Allocate(units));
    }
    game
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Position {
    Main,
    Developed,
    IncomingRemoval,
    IncomingCreature,
    IncomingArtifact,
    IncomingAbility,
    OwnSorcery,
    OwnCreature,
    Attacked,
    Combat,
    Damaged,
    Tokens,
    IncomingBlue,
    IncomingTwo,
    FourthTurn,
    OwnGraveyard,
    Planeswalker,
}

impl Position {
    /// Start with the ordinary main phase. Some spells require a very specific
    /// response window or board. Try a different one only if the card cannot
    /// be played, never to silence a failure of the engine or the replay.
    pub fn candidates() -> impl Iterator<Item = Self> {
        use Position::*;
        [
            Main,
            Developed,
            IncomingRemoval,
            IncomingCreature,
            IncomingArtifact,
            IncomingAbility,
            OwnSorcery,
            OwnCreature,
            Attacked,
            Combat,
            Damaged,
            Tokens,
            IncomingBlue,
            IncomingTwo,
            FourthTurn,
            OwnGraveyard,
            Planeswalker,
        ]
        .into_iter()
    }

    fn active(self) -> PlayerId {
        use Position::*;
        match self {
            IncomingRemoval | IncomingCreature | IncomingArtifact | IncomingAbility | Attacked
            | IncomingBlue | IncomingTwo => B,
            _ => A,
        }
    }

    pub fn setup(self, lib: &Library, card: &str, seed: u64) -> Result<(Script, ObjectId), String> {
        use Position::*;
        let extra = if matches!(self, Main) {
            &[][..]
        } else {
            SUPPORT
        };
        let names = [LANDS, CREATURES, OTHER, GRAVE, extra]
            .into_iter()
            .flatten()
            .copied()
            .chain(matches!(self, Planeswalker).then_some("Karn Liberated"))
            .chain([card]);
        let catalog = lib
            .catalog_for(&CardCatalog::default(), names)
            .map_err(|e| e.join(" | "))?;
        let mut s = Scenario::new(GameConfig::commander(2), Arc::new(catalog), seed);
        let combat = matches!(self, Attacked | Combat);
        s.turn(
            self.active(),
            if combat {
                Step::BeginningOfCombat
            } else {
                Step::PrecombatMain
            },
        );
        if matches!(self, FourthTurn) {
            // A regular two-seat game with no extra turns. Keep
            // early-turn prohibitions live in every earlier fixture.
            s.st.turn.turn_number = 7;
            s.st.players[A.index()].turns_started = 4;
            s.st.players[B.index()].turns_started = 3;
        }
        for p in [A, B] {
            s.cards(p, Battlefield, LANDS);
            if matches!(self, Attacked) && p == B {
                s.card(p, Battlefield, "Grizzly Bears");
            } else {
                s.cards(p, Battlefield, CREATURES);
            }
            s.cards(p, Battlefield, OTHER);
            s.cards(p, Graveyard, GRAVE);
            s.cards(p, Hand, &["Forest", "Shock", "Walking Corpse", "Manalith"]);
            s.library(p, "Forest", 16);
            for group in [GRAVE, LANDS, CREATURES] {
                s.cards(p, Library, group);
            }
            if p == A || !matches!(self, Main) {
                for t in ManaType::ALL {
                    s.st.players[p.0 as usize].mana_pool.add(t, 4);
                }
            }
        }
        if !matches!(self, Main) {
            s.card(A, Battlefield, LEGEND);
            let monk = s.card(A, Battlefield, "Rhox War Monk");
            s.cards(B, Hand, &["Serra Angel", "Opt"]);
            s.cards(A, Hand, &["Divination", "Ornithopter", "Raise the Alarm"]);
            if matches!(self, Planeswalker) {
                let walker = s.card(A, Battlefield, "Karn Liberated");
                s.counters(walker, card_model::CounterKind::LOYALTY, 6);
            }
            if matches!(self, Developed) {
                s.cards(A, Battlefield, LANDS);
                s.cards(
                    A,
                    Battlefield,
                    &[
                        "Fire Elemental",
                        "Goblin Piker",
                        "Bonesplitter",
                        "Snow-Covered Forest",
                    ],
                );
                s.card(B, Exile, "Walking Corpse");
                let aura = s.card(A, Battlefield, "Holy Strength");
                s.attach(aura, monk);
                s.st.players[1].life_lost_this_turn = 1;
                s.life(B, 39);
            }
            if matches!(self, IncomingAbility) {
                s.card(B, Battlefield, "Evolving Wilds");
            }
        }
        // Some cards can only be cast from the player's graveyard.
        // The normal priority menu must supply the permission.
        let origin = if matches!(self, OwnGraveyard) {
            Graveyard
        } else {
            Hand
        };
        let id = s.card(A, origin, card);
        let mut game = Script::new(s.build());
        match self {
            Main | Developed | Combat | FourthTurn | OwnGraveyard | Planeswalker => {}
            IncomingRemoval => {
                pay(game.cast("Shock").target(LEGEND)).pass();
            }
            IncomingCreature => {
                pay(game.cast("Serra Angel")).pass();
            }
            IncomingArtifact => {
                pay(game.cast("Manalith")).pass();
            }
            IncomingAbility => {
                pay(game.activate("Evolving Wilds")).pass();
            }
            IncomingBlue => {
                pay(game.cast("Opt")).pass();
            }
            IncomingTwo => {
                pay(game.cast("Walking Corpse")).pass();
            }
            OwnSorcery => {
                pay(game.cast("Divination"));
            }
            OwnCreature => {
                pay(game.cast("Walking Corpse"));
            }
            Damaged => {
                pay(game.cast("Shock").target("Canyon Minotaur")).pass_all();
            }
            Tokens => {
                pay(game.cast("Raise the Alarm")).pass_all();
            }
            Attacked => {
                game.pass_all().pick("attack", |_, o| {
                    matches!(o, OptionDesc::Attack { defender: A, .. })
                });
                // One decision per remaining attacker / potential blocker.
                // Decline all of them and stop before the damage step.
                for choice in [ChoiceKind::DeclareAttackers, ChoiceKind::DeclareBlockers] {
                    for _ in 0..=game.st.zones.list(Battlefield, A).len() {
                        if game.kind() != choice {
                            break;
                        }
                        game.respond(Response::Pick(vec![]));
                    }
                    if game.kind() == choice {
                        return Err("combat declaration did not finish".into());
                    }
                    if choice == ChoiceKind::DeclareAttackers {
                        game.pass_all();
                    }
                }
                if game.who() == B {
                    game.pass();
                }
            }
        }
        Ok((game, id))
    }
}
