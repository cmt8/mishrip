//! D-949. See docs/rules-notes/d949-milled-entry.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield as Field, Exile, Graveyard, Hand, Library},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const TIDE: &str = "Name:Test Low Tide\nManaCost:0\nTypes:Instant\n\
 A:SP$ Mill | NumCards$ 4 | RememberMilled$ True | SubAbility$ Keep | SpellDescription$ Text.\n\
 SVar:Keep:DB$ ChangeZone | Mandatory$ True | Hidden$ True | Origin$ Graveyard,Exile | Destination$ Battlefield | ChangeType$ Creature.IsRemembered,Enchantment.IsRemembered,Land.IsRemembered | SubAbility$ Clear\n\
 SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const FOX: &str =
    "Name:Test Tide Fox\nManaCost:3\nTypes:Enchantment Creature Fox\nPT:3/1\nOracle:Text.";
const ASH: &str = "Name:Test Tide Ash\nManaCost:2\nTypes:Enchantment\n\
 R:Event$ Moved | ActiveZones$ Battlefield | Destination$ Graveyard | ValidCard$ Card.!token+OppOwn | ReplaceWith$ Away | Description$ Text.\n\
 SVar:Away:DB$ ChangeZone | Defined$ ReplacedCard | Origin$ All | Destination$ Exile | Hidden$ True\nOracle:Text.";
const CLOTH: &str =
    "Name:Test Tide Cloth\nManaCost:1\nTypes:Enchantment Aura\nK:Enchant:Creature\nOracle:Text.";
const SEAL: &str = "Name:Test Tide Seal\nManaCost:3\nTypes:Artifact\n\
 R:Event$ Moved | Origin$ Graveyard,Library | Destination$ Battlefield | ValidLKI$ Creature.Other | ActiveZones$ Battlefield | Layer$ CantHappen | Prevent$ True | Description$ Text.\nOracle:Text.";

fn scene(top: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[TIDE, FOX, ASH, CLOTH, SEAL], &[]),
        949,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(B, "Forest", 8);
    sc.card(A, Hand, "Test Low Tide");
    sc.cards(A, Library, top);
    sc.card(A, Graveyard, "Test Tide Fox");
    sc.card(A, Exile, "Forest");
    sc
}
fn cast(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, "Test Low Tide").unwrap())).join(" ");
    assert!(
        text.contains("from among the milled cards onto the battlefield")
            && text.contains("enchantment"),
        "{text}"
    );
    s.cast("Test Low Tide")
        .pay()
        .pass_all()
        .keep_graveyard_order();
    s
}

#[test]
fn cr_701_17c_a_mandatory_choice_is_limited_to_this_mill_including_a_replaced_move() {
    for exile in [false, true] {
        let mut sc = scene(&[
            "Test Tide Ash",
            "Test Tide Seal",
            "Test Tide Fox",
            "Forest",
            "Test Tide Seal",
        ]);
        if exile {
            sc.card(B, Field, "Test Tide Ash");
        }
        let mut s = cast(sc);
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        assert_eq!(s.options().len(), 2);
        let hash = s.st.state_hash();
        assert!(engine_core::step(&mut s.st, Response::Pick(vec![])).is_err());
        assert_eq!(s.st.state_hash(), hash);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pick(
                "take the land",
                |g, o| matches!(o,OptionDesc::Card{card} if g.name(*card)=="Forest"),
            );
            assert!(g.find(A, Field, "Forest").is_some());
            assert!(g.find(A, Exile, "Forest").is_some());
            assert!(g.find(A, Library, "Test Tide Ash").is_some());
            assert!(
                g.find(A, if exile { Exile } else { Graveyard }, "Test Tide Fox")
                    .is_some()
            );
            assert_eq!(g.count(|e| matches!(e, Event::LandPlayed { .. })), 0);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn cr_303_4f_614_17c_skip_impossible_choices_and_handle_a_legal_aura() {
    let mut sc = scene(&["Test Tide Fox", "Test Tide Cloth", "Plains"]);
    sc.card(B, Field, "Test Tide Seal");
    let s = cast(sc);
    assert!(s.find(A, Field, "Plains").is_some());
    assert!(s.find(A, Graveyard, "Test Tide Cloth").is_some());
    let mut sc = scene(&["Test Tide Cloth"]);
    let hosts = sc.cards(B, Field, &["Test Tide Fox"; 2]);
    let mut s = cast(sc);
    assert_eq!(s.kind(), ChoiceKind::AuraHost);
    s.pick(
        "second host",
        |_, o| matches!(o,OptionDesc::Card{card} if *card==hosts[1]),
    );
    let aura = s.find(A, Field, "Test Tide Cloth").unwrap();
    assert_eq!(s.st.object(aura).attached_to, Some(hosts[1]));
}

#[test]
fn cr_608_2d_no_card_qualifies() {
    let s = cast(scene(&["Test Tide Seal", "Test Tide Cloth"]));
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
    assert!(s.st.zones.battlefield.is_empty());
}

#[test]
fn reject_unremembered_branches_nonpermanents_and_malformed_quantities() {
    for card in [
        TIDE.replace("Creature.IsRemembered", "Creature"),
        TIDE.replace("Land.IsRemembered", "Instant.IsRemembered"),
        TIDE.replace("Mandatory$ True", "Optional$ True"),
        TIDE.replace("Mandatory$ True", "Mandatory$ True | ChangeNum$ 2"),
        TIDE.replace("Mandatory$ True", "Mandatory$ True | Tapped$ True"),
        TIDE.replace("RememberMilled$ True | ", ""),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}

// D-1366. The same public mill can offer a group as one simultaneous move.
const SURGE:&str="Name:Test Rising Tide
ManaCost:0
Types:Sorcery
A:SP$ Mill | NumCards$ 4 | RememberMilled$ True | SubAbility$ Pick | SpellDescription$ Text.
SVar:Pick:DB$ ChangeZone | Hidden$ True | Origin$ Graveyard,Exile | Destination$ Battlefield | ChangeType$ Creature.IsRemembered | ChangeNum$ 2 | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
Oracle:Mill four cards. Put up to two creatures from among those cards onto the battlefield.";
const WATCH:&str="Name:Test Tide Watch
ManaCost:1
Types:Artifact
T:Mode$ ChangesZoneAll | ValidCards$ Permanent | Destination$ Battlefield | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.
SVar:Gain:DB$ GainLife | LifeAmount$ 1
Oracle:Whenever one or more permanents enter, gain 1 life.";

fn surge(top: &[&str], effect: Option<&str>) -> Script {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[SURGE, WATCH, FOX, ASH, SEAL], &[]),
        1366,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(B, "Forest", 6);
    sc.card(A, Hand, "Test Rising Tide");
    sc.cards(A, Library, top);
    sc.card(A, Graveyard, "Test Tide Fox");
    sc.card(A, Exile, "Test Tide Fox");
    sc.card(A, Field, "Test Tide Watch");
    if let Some(effect) = effect {
        sc.card(B, Field, effect);
    }
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(s.find(A, Hand, "Test Rising Tide").unwrap())).join(" ");
    assert!(
        words.contains("up to two creature cards from among the milled cards"),
        "{words}"
    );
    s.cast("Test Rising Tide")
        .pay()
        .pass_all()
        .keep_graveyard_order();
    s
}

#[test]
fn up_to_two_from_this_mill_only_including_a_public_replacement_enter_together() {
    for away in [false, true] {
        let mut s = surge(
            &["Test Tide Fox", "Forest", "Test Tide Fox", "Test Tide Fox"],
            away.then_some("Test Tide Ash"),
        );
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        assert_eq!(
            s.decision().prim,
            engine_core::Primitive::PickN { min: 0, max: 2 }
        );
        assert_eq!(s.options().len(), 3);
        let zone = if away { Exile } else { Graveyard };
        assert!(
            s.options()
                .iter()
                .all(|o| matches!(o,OptionDesc::Card{card} if s.st.object(*card).zone==zone))
        );
        let hash = s.st.state_hash();
        assert!(engine_core::step(&mut s.st, Response::Pick(vec![0, 1, 2])).is_err());
        assert_eq!(s.st.state_hash(), hash);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.respond(Response::Pick(vec![0, 2]));
            assert_eq!(g.st.stack.len(), 1);
            assert_eq!(
                g.st.zones
                    .battlefield
                    .iter()
                    .filter(|&&id| g.name(id) == "Test Tide Fox")
                    .count(),
                2
            );
            g.pass_all();
            assert_eq!(g.st.player(A).life, 21);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn an_only_candidate_can_be_declined_and_an_impossible_entry_is_not_offered() {
    let mut s = surge(&["Test Tide Fox"], None);
    assert_eq!(
        s.decision().prim,
        engine_core::Primitive::PickN { min: 0, max: 1 }
    );
    s.respond(Response::Pick(vec![]));
    assert!(s.st.stack.is_empty());
    assert!(s.find(A, Field, "Test Tide Fox").is_none());
    let s = surge(&["Test Tide Fox"], Some("Test Tide Seal"));
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.find(A, Field, "Test Tide Fox").is_none());
    for card in [
        SURGE.replace("up to two", "two"),
        SURGE.replace("Creature.IsRemembered", "Instant.IsRemembered"),
        SURGE.replace("Origin$ Graveyard,Exile", "Origin$ Graveyard"),
        SURGE.replace("ChangeNum$ 2", "ChangeNum$ 2 | Mandatory$ True"),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}
