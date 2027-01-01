//! D-1813. Announce zero or one target, then pay to cast as the trigger resolves.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WATCH: &str = "Name:Test Dusk Tower\nManaCost:3\nTypes:Artifact\n\
T:Mode$ SpellCast | ValidCard$ Instant.wasCastFromYourHandByYou | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | Execute$ Open | TriggerDescription$ Text.\n\
SVar:Open:DB$ Play | TgtZone$ Graveyard | ValidTgts$ Sorcery.YouOwn | ValidSA$ Spell | TargetMin$ 0 | TargetMax$ 1 | Optional$ True | ReplaceGraveyard$ Exile\n\
T:Mode$ SpellCast | ValidCard$ Sorcery.wasCastFromYourHandByYou | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | Execute$ Back | Secondary$ True | TriggerDescription$ Text.\n\
SVar:Back:DB$ Play | TgtZone$ Graveyard | ValidTgts$ Instant.YouOwn | ValidSA$ Spell | TargetMin$ 0 | TargetMax$ 1 | Optional$ True | ReplaceGraveyard$ Exile\nOracle:Text.";
const FAST: &str =
    "Name:Test Swift Wind\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2\nOracle:Text.";
const SLOW: &str =
    "Name:Test Slow Echo\nManaCost:1\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 4\nOracle:Text.";
const STOP: &str = "Name:Test Bad Weather\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card\nOracle:Text.";
const PURGE: &str = "Name:Test Rogue Wind\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[WATCH, FAST, SLOW, STOP, PURGE], &[]),
        1813,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 11);
        sc.card(p, Graveyard, "Test Swift Wind");
    }
    sc.card(A, Battlefield, "Test Dusk Tower");
    sc.cards(A, Hand, &["Test Swift Wind", "Test Slow Echo"]);
    sc.cards(B, Hand, &["Test Bad Weather", "Test Rogue Wind"]);
    sc.card(B, Graveyard, "Test Slow Echo");
    sc
}

fn cast(s: &mut Script, id: ObjectId) {
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: false, .. }));
    s.pick("cast the target", |_, o| {
        *o == OptionDesc::Card { card: id }
    })
    .pay();
    assert_eq!(s.st.stack.len(), 2);
    assert!(s.st.actions_taken_this_turn.is_empty());
}

#[test]
fn cr_603_3d_and_608_2g_pay_for_a_sorcery_over_the_original_instant_then_reverse() {
    let mut sc = scene();
    sc.cards(A, Battlefield, &["Forest", "Forest"]);
    let slow = sc.card(A, Graveyard, "Test Slow Echo");
    let mut s = Script::new(sc.build());
    let id = s.find(A, Battlefield, "Test Dusk Tower").unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("up to one")
            && text.contains("from your graveyard")
            && !text.contains("without paying"),
        "{text}"
    );
    s.cast("Test Swift Wind");
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
    assert_eq!(
        s.options(),
        &[OptionDesc::Target {
            target: Target::Object(slow)
        }]
    );
    s.target_object(slow).pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        cast(g, slow);
        assert_eq!(
            g.count(|e| matches!(e, Event::ManaPaid { amount: 1, .. })),
            1
        );
        g.pass_all().pass_all();
        assert!(g.find(A, Exile, "Test Slow Echo").is_some());
        assert_eq!(g.st.player(A).life, 26);
        let fast = g.find(A, Graveyard, "Test Swift Wind").unwrap();
        g.cast("Test Slow Echo")
            .pay()
            .target_object(fast)
            .pass_all();
        cast(g, fast);
        g.pass_all().pass_all();
        assert!(g.find(A, Exile, "Test Swift Wind").is_some());
        assert!(g.find(A, Graveyard, "Test Slow Echo").is_some());
        assert_eq!(g.st.player(A).life, 32);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn cr_608_2b_decline_either_choice_or_lose_target_or_cannot_afford() {
    for case in ["skip", "decline", "departed", "unpayable"] {
        let mut sc = scene();
        let slow = sc.card(A, Graveyard, "Test Slow Echo");
        if case != "unpayable" {
            sc.card(A, Battlefield, "Forest");
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Swift Wind");
        if case == "skip" {
            s.respond(Response::Pick(vec![]));
        } else {
            s.target_object(slow);
        }
        if case == "departed" {
            s.pass()
                .cast("Test Rogue Wind")
                .target_object(slow)
                .pass_all();
        }
        s.pass_all();
        if case == "decline" {
            assert!(matches!(s.kind(), ChoiceKind::PlayNow { .. }));
            s.respond(Response::Pick(vec![]));
        }
        assert_eq!(s.st.stack.len(), 1, "{case}");
        s.pass_all();
        assert_eq!(s.st.player(A).life, 22);
        assert_eq!(
            s.find(A, Graveyard, "Test Slow Echo").is_some(),
            case != "departed"
        );
    }
}

#[test]
fn cr_614_1_recast_spell_is_exiled_even_if_countered() {
    let mut sc = scene();
    let slow = sc.card(A, Graveyard, "Test Slow Echo");
    sc.card(A, Battlefield, "Forest");
    let mut s = Script::new(sc.build());
    s.cast("Test Swift Wind").target_object(slow).pass_all();
    cast(&mut s, slow);
    s.pass()
        .cast("Test Bad Weather")
        .target("Test Slow Echo")
        .pass_all()
        .pass_all();
    assert!(s.find(A, Exile, "Test Slow Echo").is_some());
    assert!(s.find(A, Graveyard, "Test Swift Wind").is_some());
    assert_eq!(s.st.player(A).life, 22);
}

#[test]
fn reject_other_zones_owners_and_cast_terms() {
    for (a, b) in [
        ("Sorcery.YouOwn", "Sorcery.OppOwn"),
        (
            "Sorcery.wasCastFromYourHandByYou",
            "Instant.wasCastFromYourHandByYou",
        ),
        ("Sorcery.YouOwn", "Instant.YouOwn"),
        ("Secondary$ True", "Secondary$ True | ActivationLimit$ 1"),
        ("Sorcery.YouOwn", "Creature.YouOwn"),
        ("TargetMax$ 1", "TargetMax$ 2"),
        ("TgtZone$ Graveyard", "TgtZone$ Exile"),
        ("ReplaceGraveyard$ Exile", "ReplaceGraveyard$ Hand"),
        ("Optional$ True", "Optional$ False"),
        ("Optional$ True", "Optional$ True | WithoutManaCost$ True"),
    ] {
        assert!(
            !forge_test_blockers(&WATCH.replacen(a, b, 1)).is_empty(),
            "{b}"
        );
    }
}
