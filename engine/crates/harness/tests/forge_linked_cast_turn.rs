//! D-1724. Each link and use belongs to one permanent. Measure
//! both the exile turn and the size of the group on each proposal.
use card_model::describe::rules_text;
use engine_core::{
    Event, GameConfig, ObjectId, OptionDesc, PlayerId, decision::PriceRoute, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test River Watch";
const WATCH:&str="Name:Test River Watch
ManaCost:0
Types:Creature Cat Dog
PT:2/2
T:Mode$ ChangesZone | ValidCard$ Card.Self,Cat.Other+YouCtrl,Dog.Other+YouCtrl | Origin$ Any | Destination$ Battlefield | Execute$ Fetch | TriggerDescription$ Text.
SVar:Fetch:DB$ Dig | ValidTgts$ Opponent | DigNum$ 2 | ChangeNum$ All | DestinationZone$ Exile
S:Mode$ Continuous | Affected$ Card.nonLand+cmcLEPack+ExiledWithSource+ThisTurnEntered | MayPlay$ True | MayPlayLimit$ 1 | MayPlayWithoutManaCost$ True | AffectedZone$ Exile | EffectZone$ Battlefield | Description$ Text.
SVar:Pack:Count$Valid Cat.YouCtrl,Dog.YouCtrl
Oracle:Text.";
const CAT: &str = "Name:Test Scout\nManaCost:0\nTypes:Creature Cat\nPT:1/1\nK:Flash\nOracle:Flash";
const SMALL: &str = "Name:Test Pin\nManaCost:U\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | Defined$ You | SpellDescription$ Text.\nOracle:Text.";
const LARGE: &str = "Name:Test Urn\nManaCost:U U\nTypes:Artifact\nOracle:";
const STEAL: &str = "Name:Test Change\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test End\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
fn setup(top: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[WATCH, CAT, SMALL, LARGE, STEAL, STOP], &[]),
        1724,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.cards(A, Hand, &[NAME, "Test Scout", "Test End"]);
    sc.card(B, Hand, "Test Change");
    sc.cards(B, Library, top);
    sc
}
fn start(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    s.cast(NAME).pay().pass_all().target_player(B).pass_all();
    s
}
fn prices(s: &Script) -> Vec<(ObjectId, ObjectId)> {
    s.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::LimitedCast {
                card,
                source,
                route: PriceRoute::Normal,
                ..
            } => Some((*source, *card)),
            _ => None,
        })
        .collect()
}
fn take(s: &mut Script, which: ObjectId) {
    s.pick(
        "free spell",
        |_, o| matches!(o,OptionDesc::LimitedCast{card,..}if *card==which),
    )
    .pay()
    .pass_all();
}
#[test]
fn count_a_dual_type_once_apply_the_live_limit_and_spend_only_this_sources_use() {
    let mut sc = setup(&["Test Pin", "Forest", "Test Urn", "Test Pin"]);
    sc.cards(A, Battlefield, &["Island", "Island"]);
    let mut s = start(sc);
    let source = s.find(A, Battlefield, NAME).unwrap();
    let pin = s.find(B, Exile, "Test Pin").unwrap();
    let urn = s.find(B, Exile, "Test Urn").unwrap();
    let words = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        words.contains("exile the top two cards of target opponent's library")
            && words.contains("Once each turn")
            && words.contains("Cats and Dogs")
            && words.contains("this creature this turn"),
        "{words}"
    );
    assert_eq!(prices(&s), [(source, pin)]);
    assert!(!s.has(|_, o| matches!(o,OptionDesc::CastSpell{card}if *card==pin || *card==urn)));
    s.cast("Test Scout")
        .pay()
        .pass_all()
        .target_player(B)
        .pass_all();
    assert_eq!(prices(&s).len(), 3);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        take(g, urn);
        assert!(prices(g).is_empty());
        assert!(g.find(B, Battlefield, "Test Urn").is_some());
        assert_eq!(
            g.count(|e| matches!(e,Event::PriceChosen{source:id,..}if *id==source)),
            1
        );
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn another_copy_cannot_spend_its_allowance_on_a_different_link() {
    let mut sc = setup(&["Forest", "Test Pin"]);
    sc.card(A, Battlefield, NAME);
    let mut s = Script::new(sc.build());
    // The existing source and its new copy both trigger.
    s.cast(NAME).pay().pass_all();
    s.respond(engine_core::Response::Order(vec![0, 1]));
    s.target_player(B).target_player(B).pass_all().pass_all();
    let links = prices(&s);
    assert_eq!(links.len(), 1);
    assert!(!s.has(|_, o| matches!(o, OptionDesc::PlayLand { .. })));
    s.cast("Test End")
        .target_object(links[0].0)
        .pay()
        .pass_all();
    assert!(prices(&s).is_empty());
}
#[test]
fn permission_follows_the_source_but_a_spent_use_stays_spent() {
    for use_first in [true, false] {
        let mut s = start(setup(&["Test Pin", "Test Pin"]));
        let links = prices(&s);
        assert_eq!(links.len(), 2);
        if use_first {
            take(&mut s, links[0].1);
        }
        s.pass().cast("Test Change").target(NAME).pay().pass_all();
        assert!(prices(&s).is_empty());
        s.pass();
        if use_first {
            assert!(prices(&s).is_empty());
        } else {
            assert_eq!(prices(&s), links);
            take(&mut s, links[1].1);
            assert_eq!(s.st.player(B).life, 42);
        }
    }
}
#[test]
fn older_cards_stay_exiled_and_spells_still_observe_normal_timing() {
    let mut s = start(setup(&["Test Pin", "Test Urn", "Test Pin", "Forest"]));
    let older = prices(&s)[0].1;
    for _ in 0..12 {
        if s.st.turn.active == B {
            break;
        }
        s.pass_all();
    }
    assert_eq!(s.st.turn.active, B);
    s.pass();
    assert!(prices(&s).is_empty());
    s.cast("Test Scout")
        .pay()
        .pass_all()
        .target_player(B)
        .pass_all()
        .pass();
    let current = prices(&s);
    assert_eq!(current.len(), 1);
    assert_eq!(s.name(current[0].1), "Test Pin");
    assert_ne!(current[0].1, older);
    assert_eq!(s.st.object(older).zone, Exile);
    take(&mut s, current[0].1);
    assert_eq!(s.st.player(A).life, 42);
}
#[test]
fn reject_inconsistent_links_prices_and_count_sources() {
    for bad in [
        WATCH.replace("MayPlayLimit$ 1", "MayPlayLimit$ 2"),
        WATCH.replace("ExiledWithSource+", ""),
        WATCH.replace("DestinationZone$ Exile", "DestinationZone$ Graveyard"),
        WATCH.replace("Dog.YouCtrl", "Dog.OppCtrl"),
        WATCH.replace(
            "MayPlayWithoutManaCost$ True",
            "MayPlayWithoutManaCost$ False",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
