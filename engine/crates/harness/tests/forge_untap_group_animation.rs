//! D-2432. CR 205.1b, 608.2b–c, 611.2a,c and 701.26b.
use card_model::{CardType, CounterKind, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Rain Keeper";
const KEEPER: &str = "Name:Test Rain Keeper\nManaCost:3\nTypes:Legendary Planeswalker Ajani\nLoyalty:5\n\
A:AB$ Untap | Cost$ SubCounter<3/LOYALTY> | Planeswalker$ True | Ultimate$ True | ValidTgts$ Land | TargetMin$ 0 | TargetMax$ 6 | SubAbility$ Wake | SpellDescription$ Text.\n\
SVar:Wake:DB$ Animate | Defined$ Targeted | Power$ 4 | Toughness$ 3 | Types$ Creature,Frog | Duration$ Permanent\nOracle:Text.";
const BOUNCE: &str = "Name:Test Rain Wave\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Land | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> (Script, ObjectId, Vec<ObjectId>) {
    assert_eq!(forge_test_blockers(KEEPER), Vec::<String>::new());
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[KEEPER, BOUNCE], &[]),
        2432,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 6);
    }
    let walker = sc.card(A, Battlefield, NAME);
    sc.counters(walker, CounterKind::LOYALTY, 5);
    sc.card(A, Hand, "Test Rain Wave");
    let mut lands = sc.cards(
        A,
        Battlefield,
        &["Forest", "Forest", "Forest", "Forest", "Forest", "Forest"],
    );
    lands.push(sc.card(B, Battlefield, "Island"));
    for id in &lands[..6] {
        sc.tapped(*id)
    }
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(walker)).join(" ");
    assert!(
        text.to_lowercase().contains("untap up to six target lands") && text.contains("4/3 Frog"),
        "{text}"
    );
    s.activate(NAME);
    (s, walker, lands)
}
fn pick(s: &Script, ids: &[ObjectId]) -> Response {
    Response::Pick(
        ids.iter()
            .map(|&id| {
                s.options()
                    .iter()
                    .position(|o| {
                        *o == OptionDesc::Target {
                            target: Target::Object(id),
                        }
                    })
                    .unwrap()
            })
            .collect(),
    )
}
fn animated(s: &Script, id: ObjectId) {
    let c = chars(&s.st, id);
    assert!(c.is(CardType::Land) && c.is(CardType::Creature));
    assert!(c.has_subtype("Frog"));
    assert_eq!((c.power, c.toughness), (Some(4), Some(3)));
    assert!(!c.has(Keyword::Haste));
}
#[test]
fn legal_targets_untap_and_animate_when_another_is_removed() {
    let (mut s, walker, lands) = scene();
    assert!(
        s.decision()
            .validate(&pick(&s, &[lands[0], lands[0]]))
            .is_err()
    );
    s.respond(pick(&s, &[lands[0], lands[1], lands[6]]));
    s.cast("Test Rain Wave").target_object(lands[0]).pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert_eq!(g.st.object(walker).counters_of(CounterKind::LOYALTY), 2);
        assert!(g.find(A, Hand, "Forest").is_some());
        assert!(!g.st.object(lands[1]).tapped);
        for id in [lands[1], lands[6]] {
            animated(g, id);
        }
        assert!(g.st.object(lands[2]).tapped);
        assert!(!chars(&g.st, lands[2]).is(CardType::Creature));
        assert!(
            g.st.continuous
                .iter()
                .any(|e| e.source == walker && e.affected.len() == 2)
        );
        for _ in 0..35 {
            if g.st.turn.active == B {
                break;
            }
            if g.kind() == ChoiceKind::DeclareAttackers {
                g.respond(Response::Pick(vec![]));
            } else {
                g.pass();
            }
        }
        assert_eq!(g.st.turn.active, B);
        animated(g, lands[1]);
        animated(g, lands[6]);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn the_printed_limit_ends_selection_before_the_seventh_land() {
    let (mut s, _, lands) = scene();
    assert!(s.decision().validate(&pick(&s, &lands)).is_err());
    s.respond(pick(&s, &lands[..6]));
    assert_eq!(s.kind(), ChoiceKind::Priority);
    s.pass_all();
    for id in &lands[..6] {
        assert!(!s.st.object(*id).tapped);
        animated(&s, *id);
    }
    assert!(!chars(&s.st, lands[6]).is(CardType::Creature));
}
#[test]
fn zero_or_no_remaining_targets_leave_other_lands_unchanged() {
    for gone in [false, true] {
        let (mut s, _, lands) = scene();
        s.respond(pick(&s, &lands[..usize::from(gone)]));
        if gone {
            s.cast("Test Rain Wave").target_object(lands[0]).pass_all();
        }
        s.pass_all();
        assert!(s.st.object(lands[1]).tapped);
        assert!(!chars(&s.st, lands[1]).is(CardType::Creature));
    }
}
#[test]
fn unsupported_target_groups_or_animations_stay_blocked() {
    for (old, new) in [
        ("Land | TargetMin", "Creature | TargetMin"),
        ("TargetMin$ 0", "TargetMin$ 1"),
        ("Duration$ Permanent", "Duration$ UntilEndOfTurn"),
        ("Types$ Creature,Frog", "Types$ Artifact"),
    ] {
        assert!(
            !forge_test_blockers(&KEEPER.replace(old, new)).is_empty(),
            "{new}"
        );
    }
}
