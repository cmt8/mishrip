//! D-1049. Entry from a hand and/or graveyard on resolution.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Cloudburst";
const CLOUD:&str="Name:Test Cloudburst
ManaCost:X
Types:Sorcery
A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ X | SubAbility$ Rain | SpellDescription$ Text.
SVar:Rain:DB$ ChangeZone | Origin$ Hand,Graveyard | Destination$ Battlefield | ChangeType$ Land | ChangeNum$ X | Tapped$ True
SVar:X:Count$xPaid
Oracle:Text.";
const HATCH:&str="Name:Test Second Nest
ManaCost:0
Types:Instant
A:SP$ ChangeZone | Origin$ Hand,Graveyard | Destination$ Battlefield | ChangeType$ Creature.Bird+YouOwn | WithCountersType$ FINALITY | Optional$ You | SpellDescription$ Text.
Oracle:Text.";
const HARVEST:&str="Name:Test Late Harvest
ManaCost:0
Types:Instant
A:SP$ Draw | SubAbility$ Plant | SpellDescription$ Text.
SVar:Plant:DB$ ChangeZone | Origin$ Graveyard,Hand | Hidden$ True | Destination$ Battlefield | ChangeType$ Land.YouOwn | ChangeNum$ 1
Oracle:Text.";
const OWL: &str = "Name:Test Day Owl\nManaCost:2\nTypes:Creature Bird\nPT:2/2\nOracle:Text.";
const FOX: &str = "Name:Test Day Fox\nManaCost:1\nTypes:Creature Fox\nPT:2/1\nOracle:Text.";
const BAN: &str = "Name:Test Closed Nest\nManaCost:2\nTypes:Artifact\n\
R:Event$ Moved | Origin$ Graveyard,Library | Destination$ Battlefield | ValidLKI$ Creature.Other | ActiveZones$ Battlefield | Layer$ CantHappen | Prevent$ True | Description$ Text.\nOracle:Text.";
const WIND: &str = "Name:Test Sudden Wind\nManaCost:0\nTypes:Instant\n\
A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[CLOUD, HATCH, HARVEST, OWL, FOX, BAN, WIND], &[]),
        1049,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.cards(A, Battlefield, &["Forest"; 3]);
    sc
}

#[test]
fn one_limit_for_both_zones_and_no_land_play_search_or_shuffle() {
    let mut sc = scene();
    let card = sc.card(A, Hand, NAME);
    let hand = sc.card(A, Hand, "Island");
    sc.card(A, Hand, "Test Day Owl");
    let grave = sc.cards(A, Graveyard, &["Plains", "Mountain"]);
    sc.card(B, Graveyard, "Swamp");
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(card)).join(" ");
    assert!(
        words.contains("up to X land cards from your hand and/or graveyard")
            && words.contains("tapped"),
        "{words}"
    );
    s.cast(NAME).x(2).target_player(B).pay().pass_all();
    assert_eq!(s.st.player(B).life, 18);
    assert_eq!((s.kind(), s.who()), (ChoiceKind::ChooseCards, A));
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 2 });
    assert_eq!(s.options().len(), 3);
    let hash = s.st.state_hash();
    assert!(engine_core::step(&mut s.st, Response::Pick(vec![0, 1, 2])).is_err());
    assert_eq!(s.st.state_hash(), hash);
    let picks = s
        .options()
        .iter()
        .enumerate()
        .filter_map(|(i, o)| {
            matches!(o, OptionDesc::Card{card} if *card==hand || *card==grave[0]).then_some(i)
        })
        .collect::<Vec<_>>();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.respond(Response::Pick(picks.clone()));
        for name in ["Island", "Plains"] {
            let id = g.find(A, Battlefield, name).unwrap();
            assert!(g.st.object(id).tapped);
        }
        assert!(g.find(A, Graveyard, "Mountain").is_some());
        assert_eq!(g.st.player(A).lands_played_this_turn, 0);
        assert_eq!(
            g.count(|e| matches!(
                e,
                Event::SearchedLibrary { .. }
                    | Event::Revealed { .. }
                    | Event::Shuffled { .. }
                    | Event::LandPlayed { .. }
            )),
            0
        );
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn the_hand_stays_private_and_a_public_match_can_be_declined() {
    for in_grave in [false, true] {
        let mut views = Vec::new();
        for in_hand in ["Test Day Owl", "Plains"] {
            let mut sc = scene();
            sc.card(A, Hand, NAME);
            sc.card(A, Hand, in_hand);
            if in_grave {
                sc.card(A, Graveyard, "Island");
            }
            let mut s = Script::new(sc.build());
            s.cast(NAME).x(1).target_player(B).pay().pass_all();
            assert_eq!(s.kind(), ChoiceKind::ChooseCards);
            assert_eq!(
                s.options().len(),
                usize::from(in_grave) + usize::from(in_hand == "Plains")
            );
            views.push(player_view(&s.st, B));
            s.respond(Response::Pick(vec![]));
            assert_eq!(s.st.zones.battlefield.len(), 3);
        }
        assert_eq!(views[0], views[1]);
    }
}

#[test]
fn no_entry_on_zero_or_when_the_only_target_leaves() {
    for x in [0, 1] {
        let mut sc = scene();
        sc.card(A, Hand, NAME);
        sc.card(A, Hand, "Test Sudden Wind");
        sc.card(A, Graveyard, "Island");
        let fox = sc.card(B, Battlefield, "Test Day Fox");
        let mut s = Script::new(sc.build());
        s.cast(NAME).x(x).target_object(fox).pay();
        if x > 0 {
            s.cast("Test Sudden Wind")
                .target_object(fox)
                .pay()
                .pass_all();
        }
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.find(A, Graveyard, "Island").is_some());
    }
}

#[test]
fn only_the_graveyard_entry_can_be_prohibited_and_both_get_counters() {
    for ban in [false, true] {
        let mut sc = scene();
        sc.card(A, Hand, "Test Second Nest");
        let hand = sc.card(A, Hand, "Test Day Owl");
        let grave = sc.card(A, Graveyard, "Test Day Owl");
        sc.card(A, Graveyard, "Test Day Fox");
        sc.card(B, Graveyard, "Test Day Owl");
        if ban {
            sc.card(B, Battlefield, "Test Closed Nest");
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Second Nest").pay().pass_all();
        assert_eq!(s.options().len(), if ban { 1 } else { 2 });
        let selected = if ban { hand } else { grave };
        s.pick(
            "owl",
            |_, o| matches!(o,OptionDesc::Card{card} if *card==selected),
        );
        let owl = s.find(A, Battlefield, "Test Day Owl").unwrap();
        assert_eq!(s.st.object(owl).counters_of(CounterKind::FINALITY), 1);
        assert!(!s.st.objects.contains_key(&selected));
    }
}

#[test]
fn a_preceding_draw_can_supply_the_untapped_land() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Late Harvest");
    sc.card(A, Library, "Mountain");
    let mut s = Script::new(sc.build());
    s.cast("Test Late Harvest").pay().pass_all();
    assert_eq!(s.options().len(), 1);
    s.respond(Response::Pick(vec![0]));
    let land = s.find(A, Battlefield, "Mountain").unwrap();
    assert!(!s.st.object(land).tapped);
}

#[test]
fn different_zones_choosers_and_unimplemented_flags_stay_blocked() {
    for text in [
        CLOUD.replace("Hand,Graveyard", "Hand,Exile"),
        CLOUD.replace("Tapped$ True", "Tapped$ False"),
        CLOUD.replace("Tapped$ True", "DefinedPlayer$ Opponent"),
        CLOUD.replace("Tapped$ True", "Mandatory$ True"),
        CLOUD.replace("Tapped$ True", "AtRandom$ True"),
        HATCH.replace("Optional$ You", "Optional$ Targeted"),
        HATCH.replace("FINALITY", "FINALITY,P1P1"),
    ] {
        assert!(!forge_test_blockers(&text).is_empty(), "{text}");
    }
}
