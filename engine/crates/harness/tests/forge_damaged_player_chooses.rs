//! D-2289. See docs/rules-notes/d2289-damaged-player-target.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::controller_of,
    stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);
const WING: &str = "Name:Test Cliff Roc\nManaCost:2\nTypes:Creature Bird\nPT:2/2\nK:Flying\n\
T:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | CombatDamage$ True | Execute$ Break | TriggerDescription$ Text.\n\
SVar:Break:DB$ Destroy | TargetingPlayer$ TriggeredTarget | ValidTgts$ Permanent.nonLand+OppCtrl\nOracle:Text.";
const FOX: &str = "Name:Test Cliff Kit\nManaCost:1\nTypes:Creature Fox\nPT:1/2\nOracle:";
const VEIL: &str = "Name:Test Cliff Veil\nManaCost:1\nTypes:Artifact\nK:Hexproof\nOracle:Hexproof";
const COPY: &str = "Name:Test Cliff Echo\nManaCost:0\nTypes:Instant\n\
A:SP$ CopySpellAbility | TargetType$ Activated,Triggered,Instant,Sorcery | ValidTgts$ Card,Emblem | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target activated or triggered ability or instant or sorcery spell. You may choose new targets for the copy.";
const TAKE: &str = "Name:Test Cliff Theft\nManaCost:0\nTypes:Instant\n\
A:SP$ GainControl | ValidTgts$ Creature | LoseControl$ EOT | Untap$ True | AddKWs$ Haste | SpellDescription$ Text.\nOracle:Text.";

fn combat(lethal: bool, other_target: bool) -> (Script, ObjectId, Option<ObjectId>) {
    let mut sc = Scenario::new(
        GameConfig::commander(4),
        forge_test_catalog(&[WING, FOX, VEIL, TAKE, COPY], &[]),
        2289,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C, D] {
        sc.library(p, "Forest", 6);
    }
    if lethal {
        sc.life(B, 2);
    }
    let attacker = sc.card(A, Battlefield, "Test Cliff Roc");
    sc.card(D, Hand, "Test Cliff Echo");
    sc.card(A, Hand, "Test Cliff Theft");
    let own = sc.card(B, Battlefield, "Test Cliff Kit");
    let other = other_target.then(|| sc.card(C, Battlefield, "Test Cliff Kit"));
    sc.card(B, Battlefield, "Test Cliff Veil");
    sc.card(C, Battlefield, "Test Cliff Veil");
    sc.card(D, Battlefield, "Forest");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(attacker)).join(" ");
    assert!(
        text.contains("of that player's choice") && text.contains("one of your opponents controls"),
        "{text}"
    );
    s.pass_all()
        .pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: B,
            }
        })
        .pass_all();
    while s.kind() == ChoiceKind::DeclareBlockers {
        s.respond(Response::Pick(vec![]));
    }
    s.pass_all();
    (s, own, other)
}
fn target(id: ObjectId) -> OptionDesc {
    OptionDesc::Target {
        target: Target::Object(id),
    }
}

#[test]
fn defending_player_chooses_but_the_attacking_players_ability_targets() {
    let (mut s, own, other) = combat(false, true);
    assert_eq!(s.who(), B);
    // B can choose B's own creature, but not B's own hexproof permanent.
    assert_eq!(s.options(), [target(own), target(other.unwrap())]);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.target_object(own);
        assert_eq!(g.st.stack[0].controller, A);
        g.pass_all();
        assert!(g.find(B, Graveyard, "Test Cliff Kit").is_some());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn gaining_control_in_response_makes_the_opposing_target_illegal() {
    let (mut s, _, other) = combat(false, true);
    let id = other.unwrap();
    s.target_object(id)
        .cast("Test Cliff Theft")
        .target_object(id)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.object(id).zone, Battlefield);
    assert_eq!(controller_of(&s.st, id), A);
}

#[test]
fn the_copy_controller_chooses_new_targets_for_the_copy() {
    let (mut s, own, _) = combat(false, true);
    let attacker = s.find(A, Battlefield, "Test Cliff Roc").unwrap();
    s.target_object(own);
    let trigger = s.st.stack[0].id;
    s.pass()
        .pass()
        .pass()
        .cast("Test Cliff Echo")
        .target_object(trigger)
        .pass_all();
    assert_eq!(s.who(), D);
    assert!(s.options().contains(&target(attacker)));
    s.target_object(attacker);
    assert_eq!(s.st.stack[1].controller, D);
    s.pass_all();
    assert!(s.find(A, Graveyard, "Test Cliff Roc").is_some());
    assert_eq!(s.st.stack[0].controller, A);
    s.pass_all();
    assert!(s.find(B, Graveyard, "Test Cliff Kit").is_some());
}

#[test]
fn controller_picks_a_replacement_opponent_after_lethal_damage() {
    let (mut s, _, other) = combat(true, true);
    assert!(!s.st.in_game(B));
    assert_eq!((s.who(), s.kind()), (A, ChoiceKind::ChoosePlayer));
    assert_eq!(
        s.options(),
        [
            OptionDesc::Player { player: C },
            OptionDesc::Player { player: D }
        ]
    );
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick("substitute opponent", |_, o| {
            *o == OptionDesc::Player { player: D }
        });
        assert_eq!(g.who(), D);
        assert_eq!(g.options(), [target(other.unwrap())]);
        g.target_object(other.unwrap());
        assert_eq!(g.st.stack[0].controller, A);
        g.pass_all();
        assert!(g.find(C, Graveyard, "Test Cliff Kit").is_some());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn no_legal_target_needs_no_substitute() {
    let (s, _, _) = combat(true, false);
    assert!(!s.st.in_game(B));
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
}

#[test]
fn wrong_player_or_filter_cannot_assign_target_choice() {
    assert!(forge_test_blockers(WING).is_empty());
    for (was, now) in [
        ("TriggeredTarget", "Opponent"),
        ("CombatDamage$ True", "CombatDamage$ False"),
        ("ValidTarget$ Player", "ValidTarget$ Creature"),
        ("OppCtrl", "YouCtrl"),
        ("Permanent.nonLand+OppCtrl", "Permanent.OppCtrl"),
        ("DB$ Destroy", "DB$ Destroy | TargetMin$ 0 | TargetMax$ 1"),
    ] {
        assert!(
            !forge_test_blockers(&WING.replace(was, now)).is_empty(),
            "{now}"
        );
    }
}
