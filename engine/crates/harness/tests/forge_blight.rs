//! D-1254. CR 701.68, 101.4. Invented mandatory effects.
use card_model::{CounterKind as K, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{
    forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script,
    text::decision_prompt,
};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const SPIRIT: &str = "Name:Test Dusk Spirit\nManaCost:0\nTypes:Creature Spirit\nPT:2/2\nK:Flash\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Frost | TriggerDescription$ Text.\n\
 SVar:Frost:DB$ Blight | Defined$ Opponent | Num$ 2\nOracle:Text.";
const FROST: &str = "Name:Test Dusk Frost\nManaCost:0\nTypes:Instant\nA:SP$ Blight | ValidTgts$ Opponent | Num$ 1\nOracle:Text.";
const BELL: &str = "Name:Test Dusk Bell\nManaCost:1\nTypes:Artifact\n\
 T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Ring | TriggerDescription$ Text.\n\
 SVar:Ring:DB$ Draw | SubAbility$ Freeze\nSVar:Freeze:DB$ Blight | Num$ 1 | Defined$ You\nOracle:Text.";
const OX: &str = "Name:Test Dusk Ox\nManaCost:1\nTypes:Creature Ox\nPT:1/5\nK:Shroud\nOracle:";
const BUG: &str = "Name:Test Dusk Fly\nManaCost:1\nTypes:Creature Insect\nPT:1/1\nOracle:";
const SAFE: &str = "Name:Test Dusk Owl\nManaCost:2\nTypes:Creature Bird\nPT:2/3\nS:Mode$ CantPutCounter | ValidCard$ Card.Self+inZoneBattlefield | Description$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Dusk Echo\nManaCost:1\nTypes:Enchantment\n\
 R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ More | Description$ Text.\n\
 SVar:More:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ Y\nSVar:Y:ReplaceCount$CounterNum/Twice\nOracle:Text.";
const OX_NAME: &str = "Test Dusk Ox";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SPIRIT, FROST, BELL, OX, BUG, SAFE, DOUBLE], &[]),
        1254,
    );
    sc.turn(C, Step::PostcombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 9);
    }
    sc
}

#[test]
fn cr_101_4_choices_are_public_in_apnap_order_before_any_placements() {
    let mut sc = scene();
    let spell = sc.card(A, Hand, "Test Dusk Spirit");
    let a = sc.card(A, Battlefield, OX_NAME);
    let b = sc.card(B, Battlefield, OX_NAME);
    let c = sc.card(C, Battlefield, OX_NAME);
    sc.card(B, Battlefield, "Test Dusk Owl");
    sc.card(B, Battlefield, "Test Dusk Echo");
    let fly = sc.card(C, Battlefield, "Test Dusk Fly");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(spell)).join(" ");
    assert!(text.contains("each opponent blights 2"), "{text}");
    s.pass().cast("Test Dusk Spirit").pass_all().pass_all();
    assert_eq!(s.who(), C);
    assert_eq!(
        s.kind(),
        ChoiceKind::ChooseForCounters {
            kind: K::MinusOne,
            count: 2
        }
    );
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    assert_eq!(
        s.options(),
        [OptionDesc::Card { card: c }, OptionDesc::Card { card: fly }]
    );
    let prompt = decision_prompt(&player_view(&s.st, C), s.decision());
    assert!(
        prompt.contains("Blight 2")
            && prompt.contains("2 -1/-1 counters")
            && !prompt.contains("up to"),
        "{prompt}"
    );
    s.respond(Response::Pick(vec![1]));
    assert_eq!(s.who(), B);
    assert_eq!(player_view(&s.st, B).public_choices, [(C, vec![fly])]);
    assert_eq!(s.st.object(fly).counters_of(K::MinusOne), 0);
    assert_eq!(s.options(), [OptionDesc::Card { card: b }]);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mark = s.events.len();
    for g in [&mut s, &mut saved] {
        g.respond(Response::Pick(vec![0]));
        assert_eq!(g.st.object(a).counters_of(K::MinusOne), 0);
        assert_eq!(g.st.object(c).counters_of(K::MinusOne), 0);
        assert_eq!(g.st.object(b).counters_of(K::MinusOne), 4);
        assert!(g.find(C, Graveyard, "Test Dusk Fly").is_some());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
    assert_eq!(saved.events, &s.events[mark..]);
}

#[test]
fn cr_608_2d_only_the_target_player_chooses_and_the_creature_is_not_targeted() {
    for present in [true, false] {
        let mut sc = scene();
        sc.card(C, Hand, "Test Dusk Frost");
        let a = sc.card(A, Battlefield, OX_NAME);
        let b = present.then(|| sc.card(B, Battlefield, OX_NAME));
        sc.card(B, Battlefield, "Test Dusk Owl");
        let mut s = Script::new(sc.build());
        s.cast("Test Dusk Frost").target_player(B).pass_all();
        if let Some(b) = b {
            assert_eq!(s.who(), B);
            assert_eq!(s.options(), [OptionDesc::Card { card: b }]);
            s.respond(Response::Pick(vec![0]));
            assert_eq!(s.st.object(b).counters_of(K::MinusOne), 1);
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.object(a).counters_of(K::MinusOne), 0);
    }
}

#[test]
fn cr_608_2c_draw_then_blight_your_own_creature() {
    let mut sc = scene();
    sc.card(C, Battlefield, "Test Dusk Bell");
    let ox = sc.card(C, Battlefield, OX_NAME);
    let mut s = Script::new(sc.build());
    s.pass_all().pass_all();
    assert!(s.find(C, Hand, "Forest").is_some());
    assert_eq!(s.options(), [OptionDesc::Card { card: ox }]);
    s.respond(Response::Pick(vec![0]));
    assert_eq!(s.st.object(ox).counters_of(K::MinusOne), 1);
    for bad in [
        FROST.replace("Num$ 1", "Num$ X"),
        FROST.replace("Num$ 1", "Num$ 0"),
        FROST.replace("ValidTgts$ Opponent", "ValidTgts$ Creature"),
        SPIRIT.replace("Num$ 2", "Num$ 2 | RememberChanged$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
