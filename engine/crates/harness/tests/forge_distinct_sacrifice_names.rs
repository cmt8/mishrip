//! D-1368. A restriction on the names of the sacrificed group.
use card_model::{FaceDown, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Prism Press";
const PRESS:&str="Name:Test Prism Press
ManaCost:2
Types:Artifact
A:AB$ GainLife | Cost$ 1 T Sac<3/Artifact.token+WithDifferentNames/artifact tokens with different names> | LifeAmount$ 3 | SorcerySpeed$ True | SpellDescription$ Text.
Oracle:{1}, {T}, Sacrifice three artifact tokens with different names: You gain 3 life. Activate only as a sorcery.";
const INK: &str = "Name:Test Ink\nManaCost:1\nTypes:Artifact\nOracle:";
const PAGE: &str = "Name:Test Page\nManaCost:1\nTypes:Artifact\nOracle:";
const WAX: &str = "Name:Test Wax\nManaCost:1\nTypes:Artifact\nA:AB$ Mana | Cost$ T Sac<1/CARDNAME> | Produced$ G | SpellDescription$ Text.\nOracle:Text.";
const PEN: &str = "Name:Test Pen\nManaCost:1\nTypes:Artifact\nA:AB$ Mana | Cost$ T | Produced$ G | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Copy Pen\nManaCost:1\nTypes:Artifact\nA:AB$ Clone | Cost$ T | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const DENY: &str = "Name:Test Deny Print\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Activated | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";

fn scene(press: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[press, INK, PAGE, WAX, PEN, COPY, DENY], &[]),
        1368,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 4);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, NAME);
    sc
}
fn token(sc: &mut Scenario, name: &str) -> ObjectId {
    let id = sc.card(A, Battlefield, name);
    sc.st.objects.get_mut(&id).unwrap().is_token = true;
    id
}
fn available(s: &Script) -> bool {
    s.has(|s, o| matches!(o,OptionDesc::ActivateAbility{source,..}if s.name(*source)==NAME))
}
fn select(s: &mut Script, id: ObjectId) {
    assert_eq!(s.kind(), ChoiceKind::Sacrifice);
    s.pick("sacrifice", |_, o| *o == OptionDesc::Card { card: id });
}

#[test]
fn mana_can_tap_an_eligible_token_but_cannot_consume_the_only_third_name() {
    for pen in [true, false] {
        let mut sc = scene(PRESS);
        let ink = token(&mut sc, "Test Ink");
        let coin = token(&mut sc, "Test Wax");
        let third = token(&mut sc, if pen { "Test Pen" } else { "Test Page" });
        let spare = token(&mut sc, "Test Ink");
        let mut s = Script::new(sc.build());
        let src = s.find(A, Battlefield, NAME).unwrap();
        let words = rules_text(s.st.card_def(src)).join(" ");
        assert!(words.contains("with different names"), "{words}");
        assert_eq!(available(&s), pen);
        if pen {
            s.activate(NAME);
            assert!(s.has(|_, o| matches!(o,OptionDesc::TapForMana{source,..}if *source==third)));
            assert!(!s.has(|_, o| matches!(o,OptionDesc::TapForMana{source,..}if *source==coin)));
            s.pay();
            assert_eq!(s.options().len(), 4);
            select(&mut s, ink);
            assert_eq!(s.options().len(), 2);
            assert!(!s.options().contains(&OptionDesc::Card { card: spare }));
            assert!(s.st.objects.contains_key(&ink));
            let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
            for g in [&mut s, &mut saved] {
                select(g, coin);
                if g.kind() == ChoiceKind::Sacrifice {
                    select(g, third);
                }
                assert!(g.st.objects.contains_key(&spare));
                for id in [ink, coin, third] {
                    assert!(!g.st.objects.contains_key(&id));
                }
                g.pass_all();
                assert_eq!(g.st.player(A).life, 23);
            }
            assert_eq!(s.st.state_hash(), saved.st.state_hash());
        }
    }
}

#[test]
fn duplicate_name_can_supply_mana_and_an_opponents_response_cannot_restore_paid_tokens() {
    let mut sc = scene(PRESS);
    let first = token(&mut sc, "Test Wax");
    let second = token(&mut sc, "Test Wax");
    let ink = token(&mut sc, "Test Ink");
    let page = token(&mut sc, "Test Page");
    sc.card(B, Hand, "Test Deny Print");
    let mut s = Script::new(sc.build());
    assert!(available(&s));
    s.activate(NAME).pay();
    assert_eq!(s.kind(), ChoiceKind::Sacrifice);
    let remaining = if s.st.objects.contains_key(&first) {
        first
    } else {
        second
    };
    select(&mut s, remaining);
    select(&mut s, ink);
    if s.kind() == ChoiceKind::Sacrifice {
        select(&mut s, page);
    }
    assert_eq!(s.st.zones.battlefield.len(), 1);
    s.pass()
        .cast("Test Deny Print")
        .respond(Response::Pick(vec![0]))
        .pay()
        .pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.zones.battlefield.len(), 1);
    assert_eq!(s.st.player(A).life, 20);
}

#[test]
fn check_token_status_current_name_and_controller() {
    let mut sc = scene(PRESS);
    token(&mut sc, "Test Page");
    let ink = token(&mut sc, "Test Ink");
    token(&mut sc, "Test Copy Pen");
    sc.card(A, Battlefield, "Test Pen");
    let other = sc.card(B, Battlefield, "Test Wax");
    sc.st.objects.get_mut(&other).unwrap().is_token = true;
    let mut s = Script::new(sc.build());
    assert!(available(&s));
    let pen = s.find(A, Battlefield, "Test Copy Pen").unwrap();
    s.activate("Test Copy Pen")
        .target_object(ink)
        .pay()
        .pass_all();
    assert_eq!(chars(&s.st, pen).name, "Test Ink");
    assert!(!available(&s));
}

#[test]
fn a_nameless_token_cannot_supply_a_third_name() {
    let press = PRESS.replace("Artifact.token", "Permanent.token");
    let mut sc = scene(&press);
    token(&mut sc, "Test Page");
    token(&mut sc, "Test Pen");
    let hidden = token(&mut sc, "Test Ink");
    sc.st.objects.get_mut(&hidden).unwrap().face_down = Some(FaceDown::Manifest);
    let s = Script::new(sc.build());
    assert!(chars(&s.st, hidden).name.is_empty());
    assert!(!available(&s));
}

#[test]
fn reject_non_group_payments_and_unsupported_combinations() {
    for bad in [
        PRESS.replace("Sac<3", "Sac<1"),
        PRESS.replace("Sac<3", "Sac<4"),
        PRESS.replace("Sac<3", "Discard<3"),
        PRESS.replace("1 T Sac", "X T Sac"),
        PRESS.replace("1 T Sac", "1 T PayLife<1> Sac"),
        PRESS.replace("Artifact.token", "Artifact.token;Creature"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
