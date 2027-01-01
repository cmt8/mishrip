//! D-1222. See docs/rules-notes/d1222-limited-permanent-cast.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GUIDE: &str = "Test Moss Guide";
const HOST: &str = "Name:Test Moss Guide\nManaCost:3 G\nTypes:Creature Elf\nPT:1/2\n\
S:Mode$ Continuous | Condition$ PlayerTurn | Affected$ Permanent.nonLand+YouOwn+cmcLE2 | AffectedZone$ Graveyard | MayPlay$ True | MayPlayLimit$ 1 | ValidAfterStack$ Spell.cmcLE2 | EffectZone$ Battlefield | Description$ Text.\nOracle:Text.";
const RING: &str = "Name:Test Moss Ring\nManaCost:0\nTypes:Artifact\nOracle:";
const ECHO: &str =
    "Name:Test Moss Echo\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2\nOracle:Text.";
const CUBE: &str = "Name:Test Moss Cube\nManaCost:X X\nTypes:Artifact\nOracle:";
const EDGE: &str = "Name:Test Moss Edge\nManaCost:X 1\nTypes:Artifact\nOracle:";
const HILL: &str = "Name:Test Moss Hill\nManaCost:3\nTypes:Artifact\nOracle:";
const LAND: &str = "Name:Test Moss Landing\nManaCost:no cost\nTypes:Land\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test Moss Hare\nManaCost:0\nTypes:Creature Rabbit\nPT:1/1\nOracle:";
const GATE: &str = "Name:Test Moss Gate\nManaCost:0\nTypes:Artifact\nS:Mode$ Continuous | Affected$ Card.YouOwn | AffectedZone$ Graveyard | MayPlay$ True | Description$ Text.\nOracle:Text.";
const CUT: &str = "Name:Test Moss Channel\nManaCost:0\nTypes:Artifact\nS:Mode$ ReduceCost | Type$ Spell | Activator$ You | ValidCard$ Card.cmcGE5 | Amount$ 5\nOracle:Text.";
const KILL: &str = "Name:Test Moss Decay\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact\nOracle:Text.";

fn setup(active: PlayerId) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(
            &[HOST, RING, ECHO, CUBE, EDGE, HILL, LAND, GATE, CUT, KILL],
            &[],
        ),
        1222,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(active, Step::PrecombatMain);
    sc.card(A, Battlefield, GUIDE);
    sc
}
fn grant(s: &Script) -> bool {
    s.has(|_, o| matches!(o, OptionDesc::ZoneCast { .. }))
}

#[test]
fn cr_601_3_only_own_qualifying_permanent_face_then_no_second_spell() {
    let mut sc = setup(A);
    sc.cards(A, Battlefield, &["Forest"; 4]);
    sc.cards(
        A,
        Graveyard,
        &["Test Moss Echo", "Test Moss Hill", "Mountain"],
    );
    let card = sc.card(A, Graveyard, "Test Moss Landing");
    sc.card(B, Graveyard, "Test Moss Ring");
    sc.card(A, Graveyard, "Test Moss Ring");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Battlefield, GUIDE).unwrap())).join(" ");
    assert!(
        text.contains("permanent spell") && text.contains("mana value 2 or less"),
        "{text}"
    );
    assert!(!s.has(|_, o| matches!(
        o,
        OptionDesc::GraveyardPlay { .. } | OptionDesc::PlayLand { .. }
    )));
    assert_eq!(
        s.options()
            .iter()
            .filter(|o| matches!(o, OptionDesc::ZoneCast { .. }))
            .count(),
        2
    );
    let cut = s.events.len();
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pick(
            "creature",
            |_, o| matches!(o,OptionDesc::ZoneCast{card:c,face:1,..} if *c==card),
        )
        .pass_all();
        assert!(g.find(A, Battlefield, "Test Moss Hare").is_some());
        assert!(!grant(g));
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
    assert_eq!(&s.events[cut..], replay.events);
}

#[test]
fn cr_202_3e_count_every_x_and_never_apply_a_discount_beyond_the_limit() {
    for lands in [0, 6] {
        let mut sc = setup(A);
        for _ in 0..lands {
            sc.card(A, Battlefield, "Forest");
        }
        sc.card(A, Battlefield, "Test Moss Channel");
        sc.card(A, Graveyard, "Test Moss Edge");
        if lands > 0 {
            sc.card(A, Graveyard, "Test Moss Cube");
        }
        let mut s = Script::new(sc.build());
        if lands == 0 {
            assert!(!grant(&s));
            continue;
        }
        s.pick(
            "cube",
            |g, o| matches!(o,OptionDesc::ZoneCast{card,..} if g.name(*card)=="Test Moss Cube"),
        );
        assert_eq!(s.kind(), ChoiceKind::ChooseX);
        let hash = s.st.state_hash();
        match s.decision().prim {
            Primitive::PickNumber { min, max } => {
                assert_eq!((min, max), (0, 1));
                assert!(engine_core::step(&mut s.st, Response::Number(2)).is_err());
                assert_eq!(s.st.state_hash(), hash);
                s.respond(Response::Number(1));
            }
            Primitive::PickN { .. } => {
                assert_eq!(
                    s.options(),
                    &[
                        OptionDesc::AnnounceX { value: 0 },
                        OptionDesc::AnnounceX { value: 1 }
                    ]
                );
                s.respond(Response::Pick(vec![1]));
            }
            _ => panic!("{:?}", s.decision()),
        }
        s.pay().pass_all();
        assert!(s.find(A, Battlefield, "Test Moss Cube").is_some());
    }
}

#[test]
fn separate_permission_and_separate_objects_each_have_their_own_use() {
    let mut sc = setup(A);
    sc.cards(A, Battlefield, &["Test Moss Gate", GUIDE]);
    sc.cards(A, Graveyard, &["Test Moss Ring"; 3]);
    sc.card(A, Hand, "Test Moss Decay");
    let mut s = Script::new(sc.build());
    s.cast("Test Moss Ring").pass_all();
    assert!(grant(&s));
    s.pick("first", |_, o| matches!(o, OptionDesc::ZoneCast { .. }))
        .pass_all();
    assert!(grant(&s));
    s.pick("second", |_, o| matches!(o, OptionDesc::ZoneCast { .. }))
        .pass_all();
    s.cast("Test Moss Decay")
        .target("Test Moss Ring")
        .pass_all();
    assert!(s.find(A, Graveyard, "Test Moss Ring").is_some());
    assert!(!grant(&s));
}

#[test]
fn reject_mismatched_ceilings_extra_permissions_and_controller_tests() {
    for bad in [
        HOST.replace("Spell.cmcLE2", "Spell.cmcLE3"),
        HOST.replace("Spell.cmcLE2", "Spell.cmcLT2"),
        HOST.replace("Permanent.nonLand", "Card.nonLand"),
        HOST.replace("YouOwn", "YouCtrl"),
        HOST.replace("MayPlayLimit$ 1", "MayPlayLimit$ 2"),
        HOST.replace(" | Condition$ PlayerTurn", ""),
        HOST.replace(" | ValidAfterStack$ Spell.cmcLE2", ""),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn cr_118_9_alternative_cost_does_not_change_mana_value_or_turn() {
    let quick = "Name:Test Moss Scout\nManaCost:2\nTypes:Creature Elf\nPT:1/1\nK:Flash\nS:Mode$ AlternativeCost | ValidSA$ Spell.Self | EffectZone$ All | Cost$ 0 | Description$ Text.\nOracle:Text.";
    let big = quick
        .replace("Scout", "Ranger")
        .replace("ManaCost:2", "ManaCost:3");
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[HOST, quick, &big], &[]),
        1222,
    );
    sc.turn(B, Step::End);
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.card(A, Battlefield, GUIDE);
    sc.cards(
        A,
        Graveyard,
        &["Test Moss Scout", "Test Moss Ranger", "Test Moss Scout"],
    );
    let mut s = Script::new(sc.build());
    s.pass();
    assert_eq!(s.who(), A);
    assert!(!grant(&s));
    s.pass();
    assert_eq!(s.st.turn.step, Step::Upkeep);
    assert_eq!(
        s.options()
            .iter()
            .filter(|o| matches!(o, OptionDesc::ZoneCast { .. }))
            .count(),
        2
    );
    s.pick("alternate",|g,o|matches!(o,OptionDesc::ZoneCast{card,alt:Some(_),..} if g.name(*card)=="Test Moss Scout")).pass_all();
    assert!(s.find(A, Battlefield, "Test Moss Scout").is_some());
    assert!(!grant(&s));
    for _ in 0..120 {
        if grant(&s) {
            assert_eq!(s.st.turn.active, A);
            return;
        }
        match s.kind() {
            ChoiceKind::DeclareAttackers => {
                s.respond(Response::Pick(vec![]));
            }
            ChoiceKind::Priority => {
                s.pass();
            }
            _ => panic!("{:?}", s.decision()),
        }
    }
    panic!("the new turn did not restore the permission");
}
