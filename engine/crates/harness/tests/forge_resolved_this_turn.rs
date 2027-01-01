//! D-105 part 3: "if this is the second time this ability has resolved this turn"
//! (Forge `Count$ResolvedThisTurn`). Invented cards in Forge's script format, compiled the
//! way real ones are, then played. Rules text: docs/rules-notes/d105-resolved-this-turn.md.

use engine_core::actions::{GameAction, execute};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{GameConfig, ObjectId, PlayerId, Primitive, Response};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

const TOKENS: [(&str, &str); 1] = [(
    "g_1_1_test_squirrel",
    "Name:Test Squirrel Token\nManaCost:no cost\nTypes:Creature Squirrel\nPT:1/1\nOracle:Text.",
)];

fn card(name: &str, cost: &str, types: &str, body: &str) -> String {
    format!("Name:{name}\nManaCost:{cost}\nTypes:{types}\n{body}\nOracle:Text.")
}

fn muster() -> String {
    card(
        "Test Squirrel Muster",
        "G",
        "Sorcery",
        "A:SP$ Token | TokenScript$ g_1_1_test_squirrel | SpellDescription$ Text.",
    )
}

// "Whenever a token you control enters, you gain 1 life if this is the first time this
// ability has resolved this turn. If it's the second time, you gain 10. The third, 100."
fn counter_card(name: &str) -> String {
    card(
        name,
        "2",
        "Creature Rodent",
        "PT:2/2\nT:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Permanent.token+YouCtrl | TriggerZones$ Battlefield | Execute$ TrigOne | TriggerDescription$ Text.\n\
         SVar:TrigOne:DB$ GainLife | Defined$ You | LifeAmount$ 1 | ConditionCheckSVar$ N | ConditionSVarCompare$ EQ1 | SubAbility$ TrigTwo\n\
         SVar:TrigTwo:DB$ GainLife | Defined$ You | LifeAmount$ 10 | ConditionCheckSVar$ N | ConditionSVarCompare$ EQ2 | SubAbility$ TrigThree\n\
         SVar:TrigThree:DB$ GainLife | Defined$ You | LifeAmount$ 100 | ConditionCheckSVar$ N | ConditionSVarCompare$ EQ3\n\
         SVar:N:Count$ResolvedThisTurn",
    )
}

fn scenario(cards: &[String]) -> Scenario {
    let all: Vec<&str> = cards.iter().map(String::as_str).collect();
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&all, &TOKENS),
        31,
    );
    for p in [P0, P1] {
        sc.library(p, "Forest", 20);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc.cards(P0, Zone::Battlefield, &["Forest"; 8]);
    sc
}

fn settle(s: &mut Script) {
    for _ in 0..20 {
        s.pass_all();
        // Several triggers at once: any order.
        while matches!(s.decision().prim, Primitive::Order) {
            let n = s.options().len();
            s.respond(Response::Order((0..n).collect()));
        }
        if s.st.stack.is_empty() {
            return;
        }
    }
    panic!("the stack did not empty: {:?}", s.decision());
}

fn life(s: &Script, p: PlayerId) -> i32 {
    s.st.players[p.0 as usize].life
}

fn cast(s: &mut Script, name: &str) {
    s.cast(name).pay();
    settle(s);
}

fn drive_until(s: &mut Script, done: impl Fn(&Script) -> bool) {
    for _ in 0..5_000 {
        if s.next.is_none() || done(s) {
            return;
        }
        let r = match &s.decision().prim {
            Primitive::PickN { min, .. } => Response::Pick((0..*min).collect()),
            Primitive::PickNumber { min, .. } => Response::Number(*min),
            Primitive::Allocate { per_min, .. } => Response::Allocate(per_min.clone()),
            Primitive::Order => Response::Order((0..s.options().len()).collect()),
        };
        s.respond(r);
    }
    panic!("drive_until did not converge");
}

// CR 608.2 (2026-11-06): an ability resolves when it begins to resolve, and this one is
// counted as it does: the first time it is the first, then the second, the third; the
// fourth is none of the three.
#[test]
fn the_first_second_and_third_resolution_of_an_ability() {
    let mut sc = scenario(&[counter_card("Test Counter Rodent"), muster()]);
    sc.cards(P0, Zone::Battlefield, &["Test Counter Rodent"]);
    sc.cards(P0, Zone::Hand, &["Test Squirrel Muster"; 4]);
    let mut s = Script::new(sc.build());
    for expect in [1, 10, 100, 0] {
        let before = life(&s, P0);
        cast(&mut s, "Test Squirrel Muster");
        assert_eq!(life(&s, P0), before + expect);
    }
}

// "This turn": the count starts over as the next turn begins.
#[test]
fn the_count_starts_over_next_turn() {
    let mut sc = scenario(&[counter_card("Test Counter Rodent"), muster()]);
    sc.cards(P0, Zone::Battlefield, &["Test Counter Rodent"]);
    sc.cards(P0, Zone::Hand, &["Test Squirrel Muster"; 3]);
    let mut s = Script::new(sc.build());
    for _ in 0..2 {
        cast(&mut s, "Test Squirrel Muster");
    }
    let turn = s.st.turn.turn_number;
    drive_until(&mut s, |s| {
        s.st.turn.turn_number >= turn + 2
            && s.st.turn.active == P0
            && s.st.turn.step == Step::PrecombatMain
    });
    let before = life(&s, P0);
    cast(&mut s, "Test Squirrel Muster");
    assert_eq!(life(&s, P0), before + 1, "the first time this turn");
}

// CR 400.7: a new object has no memory of the old one: a second Rodent counts for itself.
#[test]
fn each_permanent_counts_its_own_ability() {
    let mut sc = scenario(&[
        counter_card("Test Counter Rodent"),
        counter_card("Test Other Rodent"),
        muster(),
    ]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Test Counter Rodent", "Test Other Rodent"],
    );
    sc.cards(P0, Zone::Hand, &["Test Squirrel Muster"; 2]);
    let mut s = Script::new(sc.build());
    let before = life(&s, P0);
    cast(&mut s, "Test Squirrel Muster");
    // Both Rodents trigger: each is at its first resolution (1 + 1).
    assert_eq!(life(&s, P0), before + 2);
    let before = life(&s, P0);
    cast(&mut s, "Test Squirrel Muster");
    assert_eq!(life(&s, P0), before + 20, "each at its second");
}

// A copy of the ability on the stack counts for the same ability (Forge: the original).
#[test]
fn a_copy_of_the_ability_counts_for_the_same_ability() {
    let mut sc = scenario(&[counter_card("Test Counter Rodent"), muster()]);
    sc.cards(P0, Zone::Battlefield, &["Test Counter Rodent"]);
    sc.cards(P0, Zone::Hand, &["Test Squirrel Muster"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Squirrel Muster").pay();
    // The Muster resolves; its token's trigger is on the stack.
    s.pass_all();
    let top = s.st.stack.last().expect("the trigger");
    let trigger: ObjectId = top.id;
    let written_on = match &top.kind {
        engine_core::stack::StackKind::Ability { source_card, .. } => *source_card,
        other => panic!("{other:?}"),
    };
    execute(
        &mut s.st,
        GameAction::CopyStackObject {
            original: trigger,
            controller: P0,
            except: Vec::new(),
            written_on,
        },
    );
    let before = life(&s, P0);
    settle(&mut s);
    assert_eq!(
        life(&s, P0),
        before + 11,
        "the copy was the second resolution"
    );
    assert_eq!(
        s.st.resolved_this_turn.len(),
        1,
        "one ability, counted twice"
    );
    assert_eq!(s.st.resolved_this_turn[0].times, 2);
}

// The text of a compiled card.
#[test]
fn the_text_of_the_count() {
    let c = counter_card("Test Counter Rodent");
    let cat = forge_test_catalog(&[&c], &TOKENS);
    let id = cat.find("Test Counter Rodent").unwrap();
    let text =
        card_model::describe::rules_text_in(cat.get(id), &|k| cat.find(k).map(|t| cat.get(t)))
            .join(" ");
    assert!(
        text.contains("the number of times this ability has resolved this turn is exactly 2"),
        "{text}"
    );
}

// Not where there is no resolving ability: a static ability can't count it.
#[test]
fn a_static_ability_stays_blocked() {
    let c = card(
        "Test Static Rodent",
        "2",
        "Creature Rodent",
        "PT:2/2\nS:Mode$ Continuous | Affected$ Card.Self | AddPower$ X | Description$ Text.\nSVar:X:Count$ResolvedThisTurn",
    );
    let b = forge_test_blockers(&c);
    assert!(!b.is_empty(), "{b:?}");
}
