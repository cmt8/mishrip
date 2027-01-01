//! D-758. See docs/rules-notes/d758-waterbend.md.
use card_model::describe::{payment_text, rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, events::TapCause,
    mana::ManaType::Green, player_view, testing::Scenario, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const BEND: &str = "Name:Test River Chorus\nManaCost:2\nTypes:Enchantment\nA:AB$ GainLife | Cost$ Waterbend<2> | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Waterbend {2}: You gain 2 life.";
const WARD: &str = "Name:Test River Gull\nManaCost:0\nTypes:Creature Bird\nPT:1/1\nK:Ward:Waterbend<2>\nOracle:Ward—Waterbend {2}";
const BREAK: &str = "Name:Test River Spark\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Destroy target creature.";
const SIDESTEP: &str = "Name:Test River Flow\nManaCost:0\nTypes:Sorcery\n\
A:SP$ Draw | NumCards$ 2 | SubAbility$ Drop | SpellDescription$ Text.\n\
SVar:Drop:DB$ Discard | Defined$ You | NumCards$ 1 | Mode$ TgtChoose | UnlessCost$ Waterbend<2> | UnlessPayer$ You\nOracle:Draw two cards. Then discard a card unless you waterbend {2}.";
const FOX: &str = "Name:Test River Fox\nManaCost:G\nTypes:Creature Fox\nPT:1/1\nOracle:";
const STONE: &str = "Name:Test River Stone\nManaCost:2\nTypes:Artifact Creature Golem\nPT:1/1\nA:AB$ Mana | Cost$ T | Produced$ G | SpellDescription$ Text.\nOracle:Text.";
const BELL: &str = "Name:Test River Bell\nManaCost:2\nTypes:Artifact\nOracle:";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[BEND, WARD, BREAK, SIDESTEP, FOX, STONE, BELL], &[]),
        758,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc
}
fn direct(source: ObjectId) -> OptionDesc {
    OptionDesc::TapToPay { source, mana: None }
}
fn waterbend(s: &mut Script, source: ObjectId) {
    s.pick("waterbend", |_, o| *o == direct(source));
}
fn accept(s: &mut Script) {
    s.pick(
        "accept",
        |_, o| matches!(o,OptionDesc::PayCost{cost} if payment_text(cost)=="Waterbend {2}"),
    );
}
#[test]
fn the_same_artifact_creature_cannot_produce_mana_and_pay_directly() {
    let mut sc = setup();
    let chant = sc.card(A, Battlefield, "Test River Chorus");
    sc.card(A, Battlefield, "Test River Stone");
    let tired = sc.card(A, Battlefield, "Test River Fox");
    sc.tapped(tired);
    sc.card(B, Battlefield, "Test River Bell");
    let s = Script::new(sc.build());
    assert!(
        !s.options()
            .iter()
            .any(|o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==chant))
    );
}
#[test]
fn direct_payments_can_tap_sick_creatures_and_share_a_cost_with_mana() {
    let mut sc = setup();
    let chant = sc.card(A, Battlefield, "Test River Chorus");
    let stone = sc.card(A, Battlefield, "Test River Stone");
    let fox = sc.card(A, Battlefield, "Test River Fox");
    sc.sick(fox);
    sc.card(B, Battlefield, "Test River Bell");
    let mut s = Script::new(sc.build());
    assert!(
        rules_text(s.st.card_def(chant))
            .join(" ")
            .contains("Waterbend {2}")
    );
    s.activate("Test River Chorus");
    assert_eq!(s.kind(), ChoiceKind::PayMana);
    assert_eq!(
        s.options().iter().filter(|o| **o == direct(stone)).count(),
        1
    );
    s.tap("Test River Stone", Green);
    assert_eq!(s.options(), &[direct(fox)]);
    let mark = s.events.len();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        waterbend(g, fox);
        assert_eq!(g.st.stack.len(), 1);
        assert!(g.st.object(fox).tapped && g.st.object(stone).tapped);
        assert_eq!(
            g.count(|e| matches!(e,Event::Tapped{object,cause:TapCause::Cost}if *object==fox)),
            1
        );
        assert_eq!(
            g.count(|e| matches!(e,Event::ManaAdded{source:Some(id),..}if *id==fox)),
            0
        );
        assert_eq!(g.st.player(A).mana_pool.total(), 0);
        g.pass_all();
        assert_eq!(g.st.player(A).life, 42);
    }
    assert_eq!(&s.events[mark..], saved.events);
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
    assert_eq!(player_view(&s.st, B), player_view(&saved.st, B));
}
#[test]
fn a_full_pool_still_offers_taps_and_the_choice_to_pay_normally() {
    for use_pool in [false, true] {
        let mut sc = setup();
        sc.cards(A, Battlefield, &["Test River Chorus", "Forest", "Forest"]);
        let rock = sc.card(A, Battlefield, "Test River Stone");
        let bell = sc.card(A, Battlefield, "Test River Bell");
        let mut s = Script::new(sc.build());
        s.tap("Forest", Green)
            .tap("Forest", Green)
            .activate("Test River Chorus");
        assert!(s.options().contains(&OptionDesc::UseManaPool));
        if use_pool {
            s.pick("pool", |_, o| *o == OptionDesc::UseManaPool);
        } else {
            waterbend(&mut s, bell);
            waterbend(&mut s, rock);
        }
        assert_eq!(
            s.st.player(A).mana_pool.total(),
            if use_pool { 0 } else { 2 }
        );
        s.pass_all();
        assert_eq!(s.st.player(A).life, 42);
    }
}
#[test]
fn ward_asks_the_opposing_player_only() {
    for pay in [false, true] {
        let mut sc = setup();
        let target = sc.card(B, Battlefield, "Test River Gull");
        sc.card(A, Hand, "Test River Spark");
        let fox = sc.card(A, Battlefield, "Test River Fox");
        let bell = sc.card(A, Battlefield, "Test River Bell");
        let mut s = Script::new(sc.build());
        s.cast("Test River Spark").target_object(target).pass_all();
        assert!(matches!(s.kind(), ChoiceKind::PayToSave { .. }));
        assert_eq!(s.who(), A);
        if pay {
            accept(&mut s);
            assert!(!s.options().contains(&direct(target)));
            waterbend(&mut s, fox);
            waterbend(&mut s, bell);
            s.pass_all();
        } else {
            s.pick("decline", |_, o| *o == OptionDesc::Decline);
        }
        assert_eq!(s.st.still_there(target), !pay);
    }
}
#[test]
fn payment_after_drawing_skips_only_the_discard() {
    let mut sc = setup();
    sc.card(A, Hand, "Test River Flow");
    let fox = sc.card(A, Battlefield, "Test River Fox");
    let bell = sc.card(A, Battlefield, "Test River Bell");
    let mut s = Script::new(sc.build());
    s.cast("Test River Flow").pass_all();
    assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
    assert_eq!(s.st.zones.list(Hand, A).len(), 2);
    accept(&mut s);
    waterbend(&mut s, fox);
    waterbend(&mut s, bell);
    assert_eq!(s.st.zones.list(Hand, A).len(), 2);
    assert!(s.st.stack.is_empty());
}
#[test]
fn reject_nonfixed_and_combined_forms() {
    for price in [
        "Waterbend<0>",
        "Waterbend<U>",
        "Waterbend<X>",
        "Waterbend<1> 1",
        "T Waterbend<2> T",
    ] {
        assert!(
            !forge_test_blockers(&BEND.replace("Waterbend<2>", price)).is_empty(),
            "{price}"
        );
    }
}
