//! D-1176. Prohibitions apply to the resolving trigger, including a delayed one.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const LEADER: &str = "Name:Test Lantern Guard\nManaCost:3\nTypes:Legendary Creature Knight\nPT:2/2\nK:Myriad\n\
S:Mode$ IgnoreLegendRule | ValidCard$ Creature.YouCtrl+token | Description$ Text.\n\
S:Mode$ CantSacrifice | ValidCard$ Creature.YouCtrl+token | ValidCause$ Triggered.YouCtrl | ForCost$ False | Description$ Text.\n\
S:Mode$ CantExile | ValidCard$ Creature.YouCtrl+token | ValidCause$ Triggered.YouCtrl | ForCost$ False | Secondary$ True | Description$ Text.\nOracle:Text.";
const ALTAR: &str = "Name:Test Lantern Altar\nManaCost:1\nTypes:Artifact\n\
A:AB$ Draw | Cost$ Sac<1/Creature> | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const EDICT: &str = "Name:Test Lantern Toll\nManaCost:0\nTypes:Artifact\nK:Flash\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Demand | TriggerDescription$ Text.\n\
 SVar:Demand:DB$ Sacrifice | Defined$ You | SacValid$ Creature\nOracle:Text.";
const SWEEP: &str =
    "DB$ ChangeZoneAll | Origin$ Battlefield | Destination$ Exile | ChangeType$ Creature";
fn combat(leader: &str, edict: &str) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[leader, ALTAR, edict], &[]),
        1176,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 5);
    }
    sc.turn(A, Step::BeginningOfCombat);
    sc.cards(
        A,
        Battlefield,
        &["Test Lantern Guard", "Test Lantern Altar"],
    );
    sc.card(A, Hand, "Test Lantern Toll");
    sc.card(B, Hand, "Test Lantern Toll");
    let mut s = Script::new(sc.build());
    s.pass_all()
        .pick("attack", |_, o| {
            matches!(o, OptionDesc::Attack { defender: B, .. })
        })
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::Myriad);
    s.respond(Response::Pick(vec![0]));
    for _ in 0..30 {
        if s.st.turn.step == Step::EndOfCombat {
            break;
        }
        if s.kind() == ChoiceKind::DeclareBlockers {
            s.respond(Response::Pick(vec![]));
        } else {
            s.pass();
        }
    }
    assert_eq!(s.st.turn.step, Step::EndOfCombat);
    assert_eq!(s.st.stack.len(), 1);
    s
}

#[test]
fn the_legend_exception_and_the_delayed_exile_restriction_are_independent() {
    for protect in [true, false] {
        let leader = LEADER
            .lines()
            .filter(|l| protect || !l.contains("CantExile"))
            .collect::<Vec<_>>()
            .join("\n");
        let mut s = combat(&leader, EDICT);
        let token =
            s.st.zones
                .battlefield
                .iter()
                .copied()
                .find(|&id| s.st.object(id).is_token)
                .unwrap();
        let text = rules_text(s.st.card_def(token)).join(" ");
        assert!(text.contains("can't cause you to sacrifice"), "{text}");
        assert_eq!(text.contains("can't cause you to exile"), protect, "{text}");
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            assert!(g.st.stack.is_empty() && g.st.delayed.is_empty());
            assert_eq!(g.st.still_there(token), protect);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn your_mass_exile_leaves_the_token_but_an_opponents_does_not() {
    let edict = EDICT.replace("DB$ Sacrifice | Defined$ You | SacValid$ Creature", SWEEP);
    for own in [true, false] {
        let mut s = combat(LEADER, &edict);
        s.pass_all();
        if !own {
            s.pass();
        }
        s.cast("Test Lantern Toll").pass_all().pass_all();
        let remains = s.find(A, Battlefield, "Test Lantern Guard");
        assert_eq!(remains.is_some(), own);
        assert!(s.find(A, Exile, "Test Lantern Guard").is_some());
        if let Some(token) = remains {
            assert!(s.st.object(token).is_token);
        }
    }
}
#[test]
fn your_trigger_cannot_choose_the_token_but_an_activation_cost_can() {
    let mut s = combat(LEADER, EDICT);
    s.pass_all();
    let token =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .find(|&id| s.st.object(id).is_token)
            .unwrap();
    let original =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .find(|&id| s.name(id) == "Test Lantern Guard" && id != token)
            .unwrap();
    s.cast("Test Lantern Toll").pass_all().pass_all();
    assert_eq!(s.kind(), ChoiceKind::Sacrifice);
    assert_eq!(s.options(), &[OptionDesc::Card { card: original }]);
    s.respond(Response::Pick(vec![0]));
    assert!(s.st.still_there(token));
    s.activate("Test Lantern Altar")
        .pick("token", |_, o| *o == OptionDesc::Card { card: token })
        .pass_all();
    assert!(!s.st.still_there(token));
}
#[test]
fn restrictions_need_the_proper_source_controller_and_context() {
    assert!(forge_test_blockers(LEADER).is_empty());
    for bad in [
        LEADER.replace("Triggered.YouCtrl", "Activated.YouCtrl"),
        LEADER.replace("Triggered.YouCtrl", "Triggered.OppCtrl"),
        LEADER.replace("ForCost$ False", "ForCost$ True"),
        LEADER.replace("Creature.YouCtrl+token", "Creature.token"),
        LEADER.replace(
            "Secondary$ True",
            "Secondary$ True | ActiveZones$ Graveyard",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
