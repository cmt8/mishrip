//! D-2718. Attack trigger with an intervening subtype requirement.
use card_model::{CardType, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, layers::chars, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Cloud Barge";
const BARGE: &str = "Name:Test Cloud Barge\nManaCost:3\nTypes:Artifact Vehicle\nPT:4/5\nK:Flying\n\
T:Mode$ Attacks | ValidCard$ Card.Self | IsPresent$ Card.Time Lord+YouCtrl | TriggerZones$ Battlefield | Execute$ Grant | TriggerDescription$ Text.\n\
SVar:Grant:DB$ Effect | StaticAbilities$ Wave | Triggers$ Stop | SubAbility$ Travel\n\
SVar:Travel:DB$ Planeswalk | Optional$ True\n\
SVar:Wave:Mode$ Continuous | Affected$ Card.YouCtrl | AffectedZone$ Stack | AddKeyword$ Cascade | Description$ Text.\n\
SVar:Stop:Mode$ SpellCast | EffectZone$ Command | ValidCard$ Card.YouCtrl | Execute$ Close | Static$ True\n\
SVar:Close:DB$ ChangeZone | Origin$ Command | Destination$ Exile | Defined$ Self\n\
K:Crew:2\nOracle:Flying\\nCrew 2";
const PILOT: &str =
    "Name:Test Moon Pilot\nManaCost:1\nTypes:Creature Human Pilot\nPT:2/2\nOracle:Text.";
const LORD: &str =
    "Name:Test Blue Traveler\nManaCost:0\nTypes:Creature Time Lord\nPT:2/2\nK:Flash\nOracle:Flash";
const RELIC: &str =
    "Name:Test Blue Relic\nManaCost:2\nTypes:Kindred Artifact Time Lord\nOracle:Text.";
const DUST: &str = "Name:Test Silver Dust\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const LIGHT: &str = "Name:Test Sunbeam\nManaCost:1\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:Text.";
const HIT: &str = "Name:Test Sun Spark\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const WAVE: &str = "Name:Test Cloud Wave\nManaCost:2\nTypes:Instant\nK:Cascade\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Cascade";
fn attack(which: Option<&str>) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[BARGE, PILOT, LORD, RELIC, DUST, LIGHT, HIT, WAVE], &[]),
        2718,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B] {
        sc.library(p, "Island", 12);
    }
    sc.card(A, Library, "Test Sun Spark");
    let barge = sc.card(A, Battlefield, NAME);
    let pilot = sc.card(A, Battlefield, "Test Moon Pilot");
    sc.cards(A, Battlefield, &["Island", "Island"]);
    sc.cards(
        A,
        Hand,
        &[
            "Test Sunbeam",
            "Test Sunbeam",
            "Test Cloud Wave",
            "Test Blue Traveler",
        ],
    );
    sc.card(B, Battlefield, "Test Blue Traveler");
    sc.card(B, Hand, "Test Silver Dust");
    if let Some(name) = which {
        sc.card(A, Battlefield, name);
    }
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(barge)).join(" ");
    assert!(
        text.contains("Time Lord")
            && text.contains("you cast this turn has cascade")
            && text.contains("you may planeswalk"),
        "{text}"
    );
    assert!(!chars(&s.st, barge).is(CardType::Creature));
    s.activate(NAME)
        .pick("crew", |_, o| *o == OptionDesc::Card { card: pilot });
    if s.kind() == ChoiceKind::TapForCost {
        s.pick("finish", |_, o| *o == OptionDesc::Decline);
    }
    s.pass_all();
    assert!(chars(&s.st, barge).is(CardType::Creature));
    assert!(s.st.stack.is_empty());
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker: barge,
            defender: B,
        }
    });
    if s.kind() == ChoiceKind::DeclareAttackers {
        s.respond(Response::Pick(vec![]));
    }
    s
}
#[test]
fn only_you_need_the_subtype_and_the_effect_rechecks_at_resolution() {
    let mut s = attack(None);
    assert!(s.st.stack.is_empty());
    s.cast("Test Blue Traveler").pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(player_view(&s.st, A).players[0].next_cascades, 0);
    for replace in [false, true] {
        let mut s = attack(Some("Test Blue Traveler"));
        assert_eq!(s.st.stack.len(), 1);
        let lord = s.find(A, Battlefield, "Test Blue Traveler").unwrap();
        s.pass()
            .cast("Test Silver Dust")
            .target_object(lord)
            .pass_all();
        assert!(!s.st.still_there(lord));
        if replace {
            s.cast("Test Blue Traveler").pass_all();
        }
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(
            player_view(&s.st, B).players[0].next_cascades,
            usize::from(replace)
        );
    }
}
#[test]
fn a_kindred_permanent_qualifies_and_the_grant_survives_removal() {
    let mut s = attack(Some("Test Blue Relic"));
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(player_view(&s.st, B).players[0].next_cascades, 1);
    s.pass().cast("Test Silver Dust").target(NAME).pass_all();
    assert!(s.find(A, Graveyard, NAME).is_some());
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.cast("Test Sunbeam").pay();
        assert_eq!(g.st.stack.len(), 2);
        assert_eq!(player_view(&g.st, B).players[0].next_cascades, 0);
        g.pass_all();
        assert!(matches!(g.kind(), ChoiceKind::PlayNow { free: true, .. }));
        g.respond(Response::Pick(vec![0])).pass_all().pass_all();
        assert_eq!(g.st.player(A).life, 46);
        g.cast("Test Sunbeam").pay();
        assert_eq!(g.st.stack.len(), 1);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn cascade_on_the_spell_and_the_new_grant_each_trigger() {
    let mut s = attack(Some("Test Blue Traveler"));
    s.pass_all().cast("Test Cloud Wave").pay();
    if s.kind() == ChoiceKind::OrderTriggers {
        s.respond(Response::Order(vec![0, 1]));
    }
    assert_eq!(s.st.stack.len(), 3);
}
#[test]
fn other_grant_shapes_and_plane_actions_stay_blocked() {
    for bad in [
        BARGE.replace("Optional$ True", "Optional$ False"),
        BARGE.replace("AddKeyword$ Cascade", "AddKeyword$ Storm"),
        BARGE.replace("AffectedZone$ Stack", "AffectedZone$ Hand"),
        BARGE.replace("Static$ True", "Static$ False"),
        BARGE.replace("ValidCard$ Card.YouCtrl", "ValidCard$ Card"),
        BARGE.replace("Destination$ Exile", "Destination$ Hand"),
        BARGE.replace("DB$ Planeswalk", "DB$ Planeswalk | Defined$ Opponent"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
