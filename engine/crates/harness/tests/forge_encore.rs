//! D-248. See docs/rules-notes/d248-encore.md.
use card_model::Keyword;
use engine_core::actions::{GameAction, execute};
use engine_core::declaration::{Duty, Refusal};
use engine_core::events::LossReason;
use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::*;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    player_view, step,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const BIRD: &str = "Name:Test Shadow Lark\nManaCost:3 U\nTypes:Creature Bird\nPT:2/2\nK:Flying\nK:Vigilance\nK:Encore:1 U\nOracle:Text.";
const EXTRA: &str = "Name:Test Sky Patrol\nManaCost:0\nTypes:Instant\n\
    A:SP$ AddPhase | ExtraPhase$ Combat | ConditionPhases$ Main1,Main2 | ConditionPlayerTurn$ True | SpellDescription$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Mirror Gallery\nManaCost:0\nTypes:Enchantment\n\
    R:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | ReplaceWith$ Twin | Description$ Text.\n\
    SVar:Twin:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
const TAX: &str = "Name:Test Gate Fee\nManaCost:0\nTypes:Enchantment\n\
    S:Mode$ CantAttackUnless | ValidCard$ Creature | Target$ You | Cost$ 2 | Description$ Creatures can't attack you unless their controller pays {2} for each creature they control that's attacking you.\n\
    Oracle:Creatures can't attack you unless their controller pays {2} for each creature they control that's attacking you.";
const COPY: &str = "Name:Test Nest Mirror\nManaCost:0\nTypes:Instant\n\
    A:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn scene(mana: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[BIRD, DOUBLE, TAX, COPY, EXTRA], &[]),
        248,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 12);
    }
    for _ in 0..mana {
        sc.card(A, Battlefield, "Island");
    }
    sc.card(A, Graveyard, "Test Shadow Lark");
    sc
}

fn advance(s: &mut Script, until: impl Fn(&Script) -> bool) {
    for _ in 0..150 {
        if until(s) {
            return;
        }
        if s.kind() == ChoiceKind::Priority {
            s.pass();
            continue;
        }
        let answer = match &s.decision().prim {
            Primitive::PickN { min, .. } => Response::Pick((0..*min).collect()),
            Primitive::PickNumber { min, .. } => Response::Number(*min),
            Primitive::Allocate { per_min, .. } => Response::Allocate(per_min.clone()),
            Primitive::Order => Response::Order((0..s.options().len()).collect()),
        };
        s.respond(answer);
    }
    panic!("never reached requested step");
}

fn birds(s: &Script) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.st.object(id).is_token && s.name(id) == "Test Shadow Lark")
        .collect()
}

#[test]
fn only_a_sorcery_speed_activation_from_your_own_graveyard() {
    for (mana, when, offered) in [
        (1, Step::PrecombatMain, false),
        (2, Step::BeginningOfCombat, false),
        (2, Step::PrecombatMain, true),
    ] {
        let mut sc = scene(mana);
        sc.turn(A, when);
        sc.card(A, Hand, "Test Shadow Lark");
        sc.card(A, Battlefield, "Test Shadow Lark");
        sc.card(B, Graveyard, "Test Shadow Lark");
        let s = Script::new(sc.build());
        let source = s.find(A, Graveyard, "Test Shadow Lark").unwrap();
        let text = card_model::describe::rules_text(s.st.card_def(source)).join(" ");
        assert!(
            text.contains("Encore {1}{U}") && text.contains("this turn if able"),
            "{text}"
        );
        let choices: Vec<_> = s
            .options()
            .iter()
            .filter_map(|o| match o {
                OptionDesc::ActivateAbility { source, .. } => Some(*source),
                _ => None,
            })
            .collect();
        assert_eq!(
            choices,
            offered.then_some(source).into_iter().collect::<Vec<_>>()
        );
    }
}

#[test]
fn additional_copies_keep_their_assignment_and_all_are_sacrificed_together() {
    let mut sc = scene(2);
    sc.card(A, Battlefield, "Test Mirror Gallery");
    sc.card(A, Hand, "Test Sky Patrol");
    let mut s = Script::new(sc.build());
    s.activate("Test Shadow Lark").pay();
    assert!(s.find(A, Exile, "Test Shadow Lark").is_some());
    assert!(birds(&s).is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::SpellCast { .. })), 0);
    s.pass_all();
    let ids = birds(&s);
    assert_eq!(ids.len(), 4);
    s.cast("Test Sky Patrol").pay().pass_all();
    for &id in &ids {
        let c = chars(&s.st, id);
        assert!(c.has(Keyword::Flying) && c.has(Keyword::Haste));
        assert!(!s.st.object(id).tapped);
    }
    let view = player_view(&s.st, B);
    for player in [B, C] {
        assert_eq!(
            view.battlefield
                .iter()
                .filter(|o| o.attack_this_turn == [player])
                .count(),
            2
        );
    }
    let saved = load_json(&save_json(&s.st)).unwrap();
    assert_eq!(s.st.state_hash(), saved.state_hash());
    let mut s = Script::new(saved);
    advance(&mut s, |s| s.kind() == ChoiceKind::DeclareAttackers);
    let plan = player_view(&s.st, A).declaration_rules.unwrap().rules;
    assert_eq!(plan.creatures.len(), 4);
    assert_eq!(
        plan.judge(&[None; 4]),
        Err(Refusal::Requirements {
            obeyed: 0,
            possible: 4
        })
    );
    let before = s.st.state_hash();
    assert!(step(&mut s.st, Response::Pick(Vec::new())).is_err());
    assert_eq!(before, s.st.state_hash());
    let mut assigned = Vec::new();
    for _ in 0..4 {
        let [OptionDesc::Attack { attacker, defender }] = s.options() else {
            panic!("{:?}", s.decision())
        };
        let duty = plan
            .creatures
            .iter()
            .find(|c| c.creature == *attacker)
            .unwrap();
        assert_eq!(
            duty.duties,
            [Duty::AttacksPlayerIfAble { player: *defender }]
        );
        assigned.push(*defender);
        s.respond(Response::Pick(vec![0]));
    }
    assigned.sort();
    assert_eq!(assigned, [B, B, C, C]);
    // CR 508.1d. Vigilance lets them attack a second time.
    // Each token must attack the same opponent again.
    assert_eq!(s.st.attack_this_turn.len(), 4);
    advance(&mut s, |s| s.kind() == ChoiceKind::DeclareAttackers);
    for _ in 0..4 {
        let [OptionDesc::Attack { attacker, defender }] = s.options() else {
            panic!("{:?}", s.decision())
        };
        assert_eq!(s.st.attack_this_turn.get(attacker).unwrap(), &[*defender]);
        s.respond(Response::Pick(vec![0]));
    }
    advance(&mut s, |s| s.st.turn.active == B);
    assert!(s.st.attack_this_turn.is_empty());
    assert_eq!((s.st.player(B).life, s.st.player(C).life), (32, 32));
    assert!(birds(&s).is_empty());
}

#[test]
fn attacking_a_taxed_player_is_optional_and_its_token_can_attack_someone_else() {
    let mut sc = scene(4);
    sc.card(B, Battlefield, "Test Gate Fee");
    let mut s = Script::new(sc.build());
    s.activate("Test Shadow Lark").pay().pass_all();
    advance(&mut s, |s| s.kind() == ChoiceKind::DeclareAttackers);
    let before = player_view(&s.st, A).declaration_rules.unwrap().rules;
    let mut optional = 0;
    for _ in 0..2 {
        if matches!(s.decision().prim, Primitive::PickN { min: 0, .. }) {
            optional += 1;
            assert!(s.has(|_, o| matches!(o, OptionDesc::Attack { defender: B, .. })));
        }
        s.pick("attack the untaxed player", |_, o| {
            matches!(o, OptionDesc::Attack { defender: C, .. })
        });
    }
    assert_eq!(optional, 1);
    assert_eq!(before.creatures.len(), 2);
    advance(&mut s, |s| s.st.turn.active == B);
    assert_eq!((s.st.player(B).life, s.st.player(C).life), (40, 36));
}

#[test]
fn count_opponents_at_resolution_and_leave_later_copies_out_of_encore() {
    let mut sc = scene(2);
    sc.card(A, Hand, "Test Nest Mirror");
    let mut s = Script::new(sc.build());
    s.activate("Test Shadow Lark").pay();
    execute(
        &mut s.st,
        GameAction::LoseGame {
            player: C,
            reason: LossReason::ZeroLife,
        },
    );
    execute(&mut s.st, GameAction::LeaveGame { player: C });
    s.pass_all();
    let ids = birds(&s);
    assert_eq!(ids.len(), 1);
    assert_eq!(s.st.attack_this_turn.get(&ids[0]).unwrap(), &[B]);
    s.cast("Test Nest Mirror")
        .target_object(ids[0])
        .pay()
        .pass_all();
    let copy = birds(&s)[1];
    assert!(!chars(&s.st, copy).has(Keyword::Haste));
    assert!(!s.st.attack_this_turn.contains_key(&copy));
    advance(&mut s, |s| s.st.turn.active == B);
    assert_eq!(birds(&s), [copy]);
    assert_eq!(s.st.player(B).life, 38);
}

#[test]
fn unsupported_prices_and_faces_stay_blocked() {
    for cost in [
        "X",
        "X:XAlternative$ Number$ConvertedManaCost",
        "CardManaCost",
        "1 U T",
        "no cost",
        "",
    ] {
        let bad = BIRD.replace("Encore:1 U", &format!("Encore:{cost}"));
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
    let bad = BIRD.replace("Creature Bird\nPT:2/2\nK:Flying", "Artifact");
    assert!(!forge_test_blockers(&bad).is_empty());
    let modal = format!(
        "{BIRD}\nAlternateMode:Modal\nALTERNATE\nName:Test Dusk Fen\nManaCost:no cost\nTypes:Land\nOracle:"
    );
    assert!(!forge_test_blockers(&modal).is_empty());
}
