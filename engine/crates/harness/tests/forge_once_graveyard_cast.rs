//! Casting from the graveyard during resolution under a once-per-turn restriction.

use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WATCH: &str = "Name:Test Broken Observatory\nManaCost:3\nTypes:Artifact\n\
 S:Mode$ ReduceCost | ValidCard$ Card.wasCastFromYourGraveyard | Type$ Spell | Activator$ You | Amount$ 1\n\
 T:Mode$ LifeLostAll | ValidPlayer$ Opponent | TriggerZones$ Battlefield | Execute$ Renew | OptionalDecider$ You | ResolvedLimit$ 1\n\
 SVar:Renew:DB$ Play | TgtZone$ Graveyard | ValidTgts$ Instant.YouOwn,Sorcery.YouOwn | ValidSA$ Spell | Optional$ True | ReplaceGraveyard$ Exile\n\
 Oracle:Whenever one or more opponents lose life, try the old lens. Do this only once each turn.";
const EACH: &str = "Name:Test Red Sky\nManaCost:0\nTypes:Instant\nA:SP$ DamageAll | ValidPlayers$ Player | NumDmg$ 3\nOracle:Text.";
const TWICE: &str = "Name:Test Two Sundowns\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | Defined$ Opponent | LifeAmount$ 2 | SubAbility$ Last\nSVar:Last:DB$ LoseLife | Defined$ Opponent | LifeAmount$ 3\nOracle:Text.";
const GAIN: &str =
    "Name:Test Moon Pie\nManaCost:1 W\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 6\nOracle:Text.";
const CHEAP: &str =
    "Name:Test Moon Cake\nManaCost:1\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2\nOracle:Text.";
const STOP: &str = "Name:Test Bad Weather\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card\nOracle:Text.";
const PURGE: &str = "Name:Test Rogue Wind\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card\nOracle:Text.";
const PAY: &str = "Name:Test Evening Star\nManaCost:2\nTypes:Artifact\nA:AB$ Draw | Cost$ PayLife<2> | NumCards$ 1\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[WATCH, EACH, TWICE, GAIN, CHEAP, STOP, PURGE, PAY], &[]),
        1206,
    );
    sc.turn(A, Step::End);
    for p in [A, B, C] {
        sc.library(p, "Forest", 11);
    }
    sc.card(A, Battlefield, "Test Broken Observatory");
    sc.cards(
        A,
        Hand,
        &[
            "Test Red Sky",
            "Test Red Sky",
            "Test Two Sundowns",
            "Test Bad Weather",
            "Test Rogue Wind",
        ],
    );
    sc
}

fn play(s: &mut Script, id: ObjectId) {
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: false, .. }));
    s.pick("cast from graveyard", |_, o| {
        *o == OptionDesc::Card { card: id }
    })
    .pay();
}

#[test]
fn cr_603_2c_and_601_2f_group_damage_prompts_once_and_discount_preserves_color() {
    let mut sc = scene();
    let card = sc.card(A, Graveyard, "Test Moon Pie");
    sc.card(B, Graveyard, "Test Moon Pie");
    sc.card(A, Graveyard, "Forest");
    sc.card(A, Battlefield, "Plains");
    let mut s = Script::new(sc.build());
    let id = s.find(A, Battlefield, "Test Broken Observatory").unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("Whenever one or more opponents lose life")
            && text.contains("from your graveyard")
            && text.contains("Do this only once each turn")
            && !text.contains("without paying"),
        "{text}"
    );
    s.cast("Test Red Sky").pass_all();
    assert!(s.options().contains(&OptionDesc::Target {
        target: Target::Object(card)
    }));
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    s.target_object(card);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        play(g, card);
        assert_eq!(g.st.actions_taken_this_turn.len(), 1);
        assert_eq!(
            g.count(|e| matches!(e, Event::ManaPaid { amount: 1, .. })),
            1
        );
        g.pass_all();
        assert_eq!(g.st.player(A).life, 43);
        assert!(g.find(A, Exile, "Test Moon Pie").is_some());
        g.cast("Test Red Sky").pass_all();
        assert!(g.st.stack.is_empty());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn cr_603_2h_only_a_completed_cast_prevents_an_earlier_trigger_from_casting() {
    for accept in [true, false] {
        let mut sc = scene();
        let first = sc.card(A, Graveyard, "Test Moon Cake");
        let second = sc.card(A, Graveyard, "Test Moon Cake");
        sc.card(A, Hand, "Test Moon Cake");
        let mut s = Script::new(sc.build());
        assert!(!s.can_cast("Test Moon Cake"));
        s.cast("Test Two Sundowns").pass_all();
        assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
        s.respond(Response::Order(vec![0, 1]))
            .target_object(first)
            .target_object(second)
            .pass_all();
        let cast = if accept {
            play(&mut s, second);
            s.cast("Test Bad Weather")
                .target("Test Moon Cake")
                .pass_all()
                .pass_all();
            second
        } else {
            s.respond(Response::Pick(vec![]));
            assert!(s.st.actions_taken_this_turn.is_empty());
            s.pass_all();
            play(&mut s, first);
            s.pass_all();
            first
        };
        assert!(s.st.stack.is_empty());
        assert!(!s.st.objects.contains_key(&cast));
        assert_eq!(s.st.player(A).life, if accept { 40 } else { 42 });
        assert_eq!(s.st.zones.exile.len(), 1);
        assert_eq!(s.st.actions_taken_this_turn.len(), 1);
        s.pass_all();
        assert_eq!(s.st.turn.active, B);
        assert!(s.st.actions_taken_this_turn.is_empty());
    }
}

#[test]
fn cr_608_2b_unpayable_and_departed_targets_leave_the_action_available() {
    let mut sc = scene();
    let priced = sc.card(A, Graveyard, "Test Moon Pie");
    let cheap = sc.card(A, Graveyard, "Test Moon Cake");
    sc.card(A, Battlefield, "Forest");
    let mut s = Script::new(sc.build());
    s.cast("Test Red Sky")
        .pass_all()
        .target_object(priced)
        .pass_all();
    assert!(s.st.actions_taken_this_turn.is_empty() && s.st.stack.is_empty());
    s.cast("Test Red Sky")
        .pass_all()
        .target_object(cheap)
        .cast("Test Rogue Wind")
        .target_object(cheap)
        .pass_all()
        .pass_all();
    assert!(s.st.actions_taken_this_turn.is_empty() && s.st.stack.is_empty());
}

#[test]
fn cr_119_4_only_the_opponents_life_payment_triggers_and_the_target_is_mandatory() {
    let mut sc = scene();
    for p in [A, B] {
        sc.card(p, Battlefield, "Test Evening Star");
    }
    let target = sc.card(A, Graveyard, "Test Moon Pie");
    sc.card(B, Graveyard, "Test Moon Cake");
    sc.card(A, Graveyard, "Forest");
    let mut s = Script::new(sc.build());
    s.activate("Test Evening Star").pay();
    assert_eq!(s.st.stack.len(), 1);
    s.pass().activate("Test Evening Star").pay();
    assert_eq!(
        s.options(),
        [OptionDesc::Target {
            target: Target::Object(target)
        }]
    );
    s.target_object(target);
    assert_eq!(s.st.stack.len(), 3);
}

#[test]
fn reject_wrong_loss_counts_extra_casts_and_malformed_replacements() {
    for bad in [
        WATCH.replace("ValidPlayer$ Opponent", "ValidPlayer$ You"),
        WATCH.replace("LifeLostAll |", "LifeLostAll | ValidAmountEach$ GT1 |"),
        WATCH.replace("ResolvedLimit$ 1", "ResolvedLimit$ 2"),
        WATCH.replace("Optional$ True", "Optional$ False"),
        WATCH.replace("ReplaceGraveyard$ Exile", "ReplaceGraveyard$ Hand"),
        WATCH.replace("DB$ Play", "DB$ Play | Amount$ All"),
        WATCH.replace("YouOwn", "OppOwn"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
