//! D-751. See docs/rules-notes/d751-impending.md.
use card_model::{CardType, CounterKind, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, PlayerId, layers::chars, player_view, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Oak Dream";
const DREAM: &str = "Name:Test Oak Dream\nManaCost:3\nTypes:Enchantment Creature Spirit\nPT:4/4\nK:Impending:1:1\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Grow | TriggerDescription$ Text.\n\
 SVar:Grow:DB$ Token | TokenScript$ oak_wood | LockTokenScript$ True | TokenTapped$ True\n\
 Oracle:Impending 1—{1}\\nWhen this enchantment enters, create a tapped land token named Test Oak Wood.";
const TOKEN: (&str, &str) = (
    "oak_wood",
    "Name:Test Oak Wood\nManaCost:no cost\nTypes:Land Forest\nOracle:",
);
const WATCH: &str = "Name:Test Oak Watch\nManaCost:2\nTypes:Artifact\nT:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature.YouCtrl | TriggerZones$ Battlefield | Execute$ Lift | TriggerDescription$ Text.\nSVar:Lift:DB$ GainLife | LifeAmount$ 2\nOracle:Whenever a creature you control enters, you gain 2 life.";
const ADD: &str = "Name:Test Extra Sun\nManaCost:0\nTypes:Instant\nA:SP$ PutCounter | ValidTgts$ Permanent | CounterType$ TIME | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
const DROP: &str = "Name:Test Early Sun\nManaCost:0\nTypes:Instant\nA:SP$ RemoveCounter | ValidTgts$ Permanent | CounterType$ TIME | CounterNum$ All | SpellDescription$ Text.\nOracle:Text.";
const LOAN: &str = "Name:Test Stolen Sun\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Gain control of target permanent.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[DREAM, WATCH, ADD, DROP, LOAN], &[TOKEN]),
        751,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 9);
    }
    sc.cards(A, Hand, &[NAME, "Test Early Sun", "Test Extra Sun"]);
    sc.card(A, Battlefield, "Forest");
    sc
}
fn time(s: &Script, id: ObjectId) -> u32 {
    s.st.object(id).counters_of(CounterKind::TIME)
}
fn creature(s: &Script, id: ObjectId) -> bool {
    chars(&s.st, id).is(CardType::Creature)
}
#[test]
fn creature_spell_enters_as_a_noncreature_and_changes_type_once_the_counter_is_removed() {
    let mut sc = setup();
    sc.card(A, Battlefield, "Test Oak Watch");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("Impending 1—{1}") && text.contains("time counter"),
        "{text}"
    );
    s.cast_with(NAME).pay();
    let spell = s.st.stack[0].id;
    assert!(creature(&s, spell));
    assert_eq!(chars(&s.st, spell).mana_value(), 3);
    s.pass_all();
    let id = s.find(A, Battlefield, NAME).unwrap();
    assert_eq!(time(&s, id), 1);
    assert!(!creature(&s, id) && !chars(&s.st, id).has_subtype("Spirit"));
    assert!(chars(&s.st, id).is(CardType::Enchantment));
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    let wood = s.find(A, Battlefield, "Test Oak Wood").unwrap();
    assert!(s.st.object(wood).tapped);
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::End);
    assert_eq!(s.st.stack.len(), 1);
    let mark = s.events.len();
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut copy] {
        g.pass_all();
        assert_eq!(time(g, id), 0);
        assert!(creature(g, id) && chars(&g.st, id).has_subtype("Spirit"));
        assert!(g.st.stack.is_empty());
        assert_eq!(g.st.player(A).life, 40);
        g.cast("Test Extra Sun").target_object(id).pay().pass_all();
        assert!(!creature(g, id));
    }
    assert_eq!(&s.events[mark..], copy.events);
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
    assert_eq!(player_view(&s.st, A), player_view(&copy.st, A));
}
#[test]
fn normal_cast_and_control_change_do_not_generate_a_countdown_at_this_end_step() {
    for transfer in [false, true] {
        let mut sc = setup();
        sc.cards(A, Battlefield, &["Forest", "Forest"]);
        sc.card(B, Hand, "Test Stolen Sun");
        let mut s = Script::new(sc.build());
        if transfer {
            s.cast_with(NAME);
        } else {
            s.cast(NAME);
        }
        s.pay().pass_all().pass_all();
        let id = s.find(A, Battlefield, NAME).unwrap();
        if transfer {
            s.pass()
                .cast("Test Stolen Sun")
                .target_object(id)
                .pay()
                .pass_all();
        } else {
            assert_eq!(time(&s, id), 0);
            s.cast("Test Extra Sun").target_object(id).pay().pass_all();
        }
        assert_eq!(creature(&s, id), !transfer);
        s.pass_all();
        assert_eq!(s.st.turn.step, Step::End);
        assert!(s.st.stack.is_empty());
        assert_eq!(time(&s, id), 1);
    }
}
#[test]
fn remove_the_last_counter_in_response() {
    let mut s = Script::new(setup().build());
    s.cast_with(NAME).pay().pass_all().pass_all().pass_all();
    let id = s.find(A, Battlefield, NAME).unwrap();
    assert_eq!(s.st.stack.len(), 1);
    s.cast("Test Early Sun").target_object(id).pay().pass_all();
    assert!(creature(&s, id));
    s.pass_all();
    assert_eq!(time(&s, id), 0);
    assert!(s.st.stack.is_empty());
}
#[test]
fn invalid_counts_costs_and_shapes_stay_blocked() {
    let base = "Name:Test Empty Wood\nManaCost:3\nTypes:Enchantment Creature Spirit\nPT:2/2\nK:Impending:1:1\nOracle:Impending 1—{1}";
    assert!(forge_test_blockers(base).is_empty());
    for bad in ["0:1", "1:X", "1:1:2", "x:1", "1:no cost"] {
        assert!(
            !forge_test_blockers(&base.replace("Impending:1:1", &format!("Impending:{bad}")))
                .is_empty(),
            "{bad}"
        );
    }
    assert!(!forge_test_blockers(&base.replace("Enchantment ", "")).is_empty());
}
