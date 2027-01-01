//! D-2028. See docs/rules-notes/d2028-damaged-graveyard.md.
use card_model::{CounterKind::PlusOne, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const VULTURE: &str = "Name:Test Hill Vulture\nManaCost:1 B\nTypes:Creature Bird\nPT:2/3\n\
 T:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | CombatDamage$ True | Execute$ Purge | TriggerDescription$ Text.\n\
 SVar:Purge:DB$ ChangeZone | Origin$ Graveyard | Destination$ Exile | TgtZone$ Graveyard | ValidTgts$ Card.OwnedBy TriggeredTarget | TargetMin$ 0 | TargetMax$ Limit | RememberChanged$ True | SubAbility$ Reward\n\
 SVar:Reward:DB$ PutCounter | CounterType$ P1P1 | CounterNum$ Bodies | SubAbility$ Heal\n\
 SVar:Heal:DB$ GainLife | LifeAmount$ Other | SubAbility$ Done\n\
 SVar:Done:DB$ Cleanup | ClearRemembered$ True\n\
 SVar:Limit:TriggerCount$DamageAmount\nSVar:Bodies:Remembered$Valid Creature\nSVar:Other:Remembered$Valid Card.nonCreature\nOracle:Text.";
const PET: &str =
    "Name:Test Hill Dog\nManaCost:1\nTypes:Artifact Creature Dog\nPT:2/2\nOracle:Text.";
const MOVE: &str = "Name:Test Hill Shift\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Hand | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Hill Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn setup() -> (Script, ObjectId, Vec<ObjectId>) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[VULTURE, PET, MOVE, KILL], &[]),
        2028,
    );
    for p in [A, B, C] {
        sc.library(p, "Island", 20);
    }
    sc.turn(A, Step::BeginningOfCombat);
    let bird = sc.card(A, Battlefield, "Test Hill Vulture");
    sc.cards(A, Hand, &["Test Hill Shift", "Test Hill Fall"]);
    sc.card(A, Graveyard, "Test Hill Dog");
    sc.card(B, Graveyard, "Island");
    let ids = sc.cards(
        C,
        Graveyard,
        &["Test Hill Dog", "Island", "Test Hill Dog", "Plains"],
    );
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(bird)).join(" ");
    assert!(
        text.contains("that player's graveyard") && text.contains("noncreature card"),
        "{text}"
    );
    s.pass_all()
        .pick("attack C", |_, o| {
            matches!(o, OptionDesc::Attack { defender: C, .. })
        })
        .pass_all();
    while s.kind() == ChoiceKind::DeclareBlockers {
        s.respond(Response::Pick(vec![]));
    }
    s.pass_all();
    assert_eq!(s.st.player(C).life, 38);
    assert!(matches!(s.kind(), ChoiceKind::ChooseTargets { .. }));
    let offered: Vec<_> = s
        .options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::Target {
                target: Target::Object(id),
            } => Some(*id),
            _ => None,
        })
        .collect();
    assert_eq!(offered, ids);
    (s, bird, ids)
}

#[test]
fn damage_limits_distinct_targets_and_rewards_read_only_the_exiled_cards() {
    for (picks, counters, life) in [
        (vec![], 0, 40),
        (vec![0, 2], 2, 40),
        (vec![1, 3], 0, 42),
        (vec![1, 2], 1, 41),
    ] {
        let (mut s, bird, _) = setup();
        assert!(
            s.decision()
                .validate(&Response::Pick(vec![0, 1, 2]))
                .is_err()
        );
        assert!(s.decision().validate(&Response::Pick(vec![1, 1])).is_err());
        let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut restored] {
            g.respond(Response::Pick(picks.clone())).pass_all();
            assert_eq!(g.st.zones.exile.len(), picks.len());
            assert_eq!(g.st.object(bird).counters_of(PlusOne), counters);
            assert_eq!(g.st.player(A).life, life);
        }
        assert_eq!(s.st.state_hash(), restored.st.state_hash());
    }
}

#[test]
fn cr608_2b_an_illegal_target_neither_counts_nor_stops_other_targets() {
    for both in [false, true] {
        let (mut s, bird, ids) = setup();
        s.respond(Response::Pick(if both { vec![0, 1] } else { vec![0] }))
            .cast("Test Hill Shift")
            .target_object(ids[0])
            .pass_all()
            .pass_all();
        assert_eq!(s.st.zones.exile.len(), usize::from(both));
        assert_eq!(s.st.object(bird).counters_of(PlusOne), 0);
        assert_eq!(s.st.player(A).life, if both { 41 } else { 40 });
    }
}

#[test]
fn cr113_7a_the_source_can_leave_before_the_rewards() {
    let (mut s, bird, _) = setup();
    s.respond(Response::Pick(vec![0, 3]))
        .cast("Test Hill Fall")
        .target_object(bird)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.zones.exile.len(), 2);
    assert_eq!(s.st.player(A).life, 41);
}

#[test]
fn reject_unrelated_limits_owners_and_counts() {
    for bad in [
        VULTURE.replace("TriggerCount$DamageAmount", "Number$2"),
        VULTURE.replace("Card.OwnedBy TriggeredTarget", "Card.YouOwn"),
        VULTURE.replace("Card.nonCreature", "Card.nonLand"),
        VULTURE.replace("RememberChanged$ True", "RememberChanged$ False"),
        VULTURE.replace("ValidTarget$ Player", "ValidTarget$ Creature"),
        VULTURE.replace(
            "CounterNum$ Bodies",
            "CounterNum$ Bodies | Defined$ Targeted",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
