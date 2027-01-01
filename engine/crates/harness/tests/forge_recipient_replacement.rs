//! D-857. CR 510.4, 611.2c, 614.5 and 616.1.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, layers::controller_of, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const HAWK: &str = "Name:Test Storm Hawk\nManaCost:2\nTypes:Creature Bird\nPT:2/3\nK:First Strike\nK:Lifelink\n\
T:Mode$ DamageDone | CombatDamage$ True | ValidSource$ Card.Self | ValidTarget$ Player | Execute$ Mark | TriggerDescription$ Text.\n\
SVar:Mark:DB$ Effect | ReplacementEffects$ Amplify | RememberObjects$ TriggeredTarget | Duration$ UntilYourNextTurn\n\
SVar:Amplify:Event$ DamageDone | ActiveZones$ Command | ValidSource$ Card,Emblem | ValidTarget$ Player.IsRemembered,Permanent.ControlledBy Player.IsRemembered | ReplaceWith$ Raise | Description$ Text.\n\
SVar:Raise:DB$ ReplaceEffect | VarName$ DamageAmount | VarValue$ N\nSVar:N:ReplaceCount$DamageAmount/Twice\nOracle:Text.";
const CAT: &str = "Name:Test Storm Cat\nManaCost:0\nTypes:Creature Cat\nPT:1/6\nK:Lifelink\nK:Flash\nOracle:Flash, lifelink";
const BURN: &str = "Name:Test Storm Spark\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Storm Turn\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | LoseControl$ EOT | Untap$ True | AddKWs$ Haste | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Storm Cut\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn hit(spec: &str, team: bool) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[spec, CAT, BURN, TAKE, KILL], &[]),
        857,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(A, Hand, &["Test Storm Spark"; 4]);
    sc.cards(A, Hand, &["Test Storm Turn", "Test Storm Cut"]);
    sc.cards(
        B,
        Hand,
        &["Test Storm Spark", "Test Storm Spark", "Test Storm Cat"],
    );
    sc.turn(A, Step::BeginningOfCombat);
    let hawk = sc.card(A, Battlefield, "Test Storm Hawk");
    let mut team_ids = vec![hawk];
    if team {
        team_ids.push(sc.card(A, Battlefield, "Test Storm Cat"));
    }
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(hawk)).join(" ");
    assert!(
        text.contains("until your next turn")
            && text.contains("that player or a permanent that player controls"),
        "{text}"
    );
    s.pass_all();
    for attacker in team_ids {
        s.pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: B,
            }
        });
    }
    for _ in 0..30 {
        match s.kind() {
            ChoiceKind::Priority if !s.st.stack.is_empty() => break,
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareBlockers => s.respond(Response::Pick(vec![])),
            other => panic!("{other:?}"),
        };
    }
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.player(B).life, 38);
    assert_eq!(s.st.player(A).life, 42);
    assert!(player_view(&s.st, C).lasting.is_empty());
    s
}
fn upkeep(s: &mut Script, p: PlayerId) {
    for _ in 0..150 {
        if s.st.turn.active == p
            && s.st.turn.step == Step::Upkeep
            && s.kind() == ChoiceKind::Priority
        {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            other => panic!("{other:?}"),
        };
    }
    panic!("unreached upkeep");
}
#[test]
fn affects_later_combat_damage_even_if_the_source_left_in_response() {
    let mut s = hit(HAWK, true);
    let hawk = s.find(A, Battlefield, "Test Storm Hawk").unwrap();
    s.cast("Test Storm Cut").target_object(hawk).pass_all();
    s.cast("Test Storm Spark").target_player(B).pass_all();
    assert_eq!(s.st.player(B).life, 37);
    assert!(s.find(A, Graveyard, "Test Storm Hawk").is_some());
    s.pass_all();
    let view = player_view(&s.st, C);
    assert_eq!(view.lasting[0].affected_player, Some(B));
    assert!(view.lasting[0].until_your_turn_begins);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mark = s.events.len();
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert_eq!(g.st.player(B).life, 35);
        assert_eq!(g.st.player(A).life, 44);
        upkeep(g, B);
        g.cast("Test Storm Spark").target_player(B).pass_all();
        g.cast("Test Storm Spark").target_player(C).pass_all();
        assert_eq!(g.st.player(B).life, 33);
        assert_eq!(g.st.player(C).life, 39);
        upkeep(g, A);
        assert!(player_view(&g.st, C).lasting.is_empty());
        g.cast("Test Storm Spark").target_player(B).pass_all();
        assert_eq!(g.st.player(B).life, 32);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
    assert_eq!(&s.events[mark..], saved.events);
}
#[test]
fn a_new_entrant_qualifies_until_it_changes_controller() {
    let mut s = hit(HAWK, false);
    s.pass_all().pass();
    s.cast("Test Storm Cat").pass_all();
    let cat = s.find(B, Battlefield, "Test Storm Cat").unwrap();
    s.cast("Test Storm Spark").target_object(cat).pass_all();
    assert_eq!(s.st.object(cat).damage_marked, 2);
    s.cast("Test Storm Turn").target_object(cat).pass_all();
    assert_eq!(controller_of(&s.st, cat), A);
    s.cast("Test Storm Spark").target_object(cat).pass_all();
    assert_eq!(s.st.object(cat).damage_marked, 3);
}
#[test]
fn two_hits_apply_two_replacements_to_the_next_event() {
    let mut s = hit(&HAWK.replace("First Strike", "Double Strike"), false);
    s.pass_all().pass_all().pass_all();
    assert_eq!(s.st.player(B).life, 34);
    assert_eq!(player_view(&s.st, C).lasting.len(), 2);
    s.cast("Test Storm Spark").target_player(B).pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
    assert_eq!(s.options().len(), 2);
    s.respond(Response::Pick(vec![1]));
    assert_eq!(s.st.player(B).life, 30);
}
#[test]
fn refuse_unrelated_filters_bindings_and_durations() {
    for bad in [
        HAWK.replace("TriggeredTarget", "You"),
        HAWK.replace("UntilYourNextTurn", "Permanent"),
        HAWK.replace("ValidTarget$ Player |", "ValidTarget$ Creature |"),
        HAWK.replace(
            "Permanent.ControlledBy Player.IsRemembered",
            "Permanent.YouCtrl",
        ),
        HAWK.replace("ActiveZones$ Command", "ActiveZones$ Battlefield"),
        HAWK.replace(
            "ReplacementEffects$ Amplify",
            "ReplacementEffects$ Amplify | Optional$ True",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
