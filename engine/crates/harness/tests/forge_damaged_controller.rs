//! D-838. Invented scripts. See docs/rules-notes/d838-damaged-controller.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, layers::chars, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WATCHER:&str="Name:Test Cook
ManaCost:1
Types:Artifact
T:Mode$ DamageDone | ValidSource$ Creature.YouCtrl | ValidTarget$ Player | CombatDamage$ True | Execute$ Choice | TriggerZones$ Battlefield | TriggerDescription$ Text.
SVar:Choice:DB$ Charm | Choices$ Provoke,Taste
SVar:Provoke:DB$ Goad | ValidTgts$ Creature | TargetsWithDefinedController$ TriggeredTarget | SpellDescription$ Text.
SVar:Taste:DB$ Dig | Defined$ TriggeredTarget | DigNum$ 1 | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ Permit | SpellDescription$ Text.
SVar:Permit:DB$ Effect | StaticAbilities$ Access | ExileOnMoved$ Exile | RememberObjects$ Remembered | SubAbility$ End
SVar:Access:Mode$ Continuous | MayPlay$ True | MayPlayIgnoreColor$ True | Affected$ Card.IsRemembered+nonLand | AffectedZone$ Exile | Description$ Text.
SVar:End:DB$ Cleanup | ClearRemembered$ True
Oracle:Whenever a creature you control deals combat damage to a player, choose one —\\n• Goad target creature that player controls.\\n• Exile the top card of that player's library. Until end of turn, you may cast that card and you may spend mana as though it were mana of any color to cast that spell.";
const RAT: &str = "Name:Test Bitter Rat\nManaCost:2\nTypes:Creature Rat\nPT:2/2\nOracle:";
const MOVE: &str = "Name:Test Move\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Gain control of target creature.";
const TEA: &str = "Name:Test Hot Tea\nManaCost:R\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:You gain 2 life.";
fn connect(with_creature: bool) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[WATCHER, RAT, MOVE, TEA], &[]),
        838,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Island", 7);
    }
    sc.cards(A, Battlefield, &["Test Cook", "Forest"]);
    let attacker = sc.card(A, Battlefield, "Test Bitter Rat");
    sc.card(A, Hand, "Test Move");
    if with_creature {
        sc.card(B, Battlefield, "Test Bitter Rat");
    }
    sc.card(C, Battlefield, "Test Bitter Rat");
    sc.card(B, Library, "Test Hot Tea");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Battlefield, "Test Cook").unwrap())).join(" ");
    assert!(
        text.contains("target creature that player controls") && text.contains("mana of any color"),
        "{text}"
    );
    for _ in 0..90 {
        match s.kind() {
            ChoiceKind::DeclareAttackers => s.pick(
                "hit B",
                |_, o| matches!(o,OptionDesc::Attack{attacker:id,defender:B} if *id==attacker),
            ),
            ChoiceKind::DeclareBlockers => s.respond(Response::Pick(vec![])),
            ChoiceKind::Priority if s.st.stack.is_empty() => s.pass(),
            ChoiceKind::ChooseModes | ChoiceKind::Priority => return s,
            k => panic!("{k:?}"),
        };
    }
    panic!("no combat damage trigger")
}
#[test]
fn cr_608_2b_goad_checks_the_actual_controller_on_selection_and_resolution() {
    for steal in [true, false] {
        let mut s = connect(true);
        let rat = s.find(B, Battlefield, "Test Bitter Rat").unwrap();
        assert_eq!(s.kind(), ChoiceKind::ChooseModes);
        s.mode(0);
        assert_eq!(
            s.options(),
            [OptionDesc::Target {
                target: Target::Object(rat)
            }]
        );
        s.target_object(rat);
        if steal {
            s.cast("Test Move").target_object(rat).pay().pass_all();
        }
        s.pass_all();
        assert_eq!(chars(&s.st, rat).controller, if steal { A } else { B });
        assert_eq!(s.st.object(rat).goaded.contains(&A), !steal);
    }
}
#[test]
fn cr_700_2a_unavailable_mode_leaves_the_exile_permission_for_that_player_only() {
    for with_creature in [false, true] {
        let mut s = connect(with_creature);
        if s.kind() == ChoiceKind::ChooseModes {
            assert_eq!(
                s.has(|_, o| *o == OptionDesc::Mode { index: 0 }),
                with_creature
            );
            s.mode(1);
        }
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        let mark = s.events.len();
        for g in [&mut s, &mut saved] {
            g.pass_all();
            assert!(g.find(B, Exile, "Test Hot Tea").is_some());
            g.cast("Test Hot Tea").pay().pass_all();
            assert_eq!(g.st.player(A).life, 42);
            assert!(g.find(B, Graveyard, "Test Hot Tea").is_some());
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
        assert_eq!(&s.events[mark..], &saved.events);
    }
}
#[test]
fn the_trigger_must_supply_the_player_and_one_creature_target() {
    for bad in [
        WATCHER.replace(
            "TargetsWithDefinedController$ TriggeredTarget",
            "TargetsWithDefinedController$ TriggeredSource",
        ),
        WATCHER.replace("ValidTgts$ Creature", "ValidTgts$ Creature | TargetMax$ 2"),
        WATCHER.replace("ValidTgts$ Creature", "ValidTgts$ Permanent"),
        WATCHER.replace("CombatDamage$ True", "CombatDamage$ False"),
        WATCHER.replace("ValidTarget$ Player", "ValidTarget$ Creature"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
