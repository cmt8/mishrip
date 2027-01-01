//! D-1287. See docs/rules-notes/d1287-roll-and-return.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId, Response,
    actions::move_object,
    layers::controller_of,
    testing::Scenario,
    turn::Step,
    zones::{LibraryPosition::Top, Zone::*},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SPELL: &str = "Name:Test Echo Vault\nManaCost:0\nTypes:Instant\n\
A:SP$ ChangeZoneAll | ChangeType$ Creature.!token+YouCtrl | Origin$ Battlefield | Destination$ Exile | RememberChanged$ True | SubAbility$ Die | SpellDescription$ Text.\n\
SVar:Die:DB$ RollDice | Sides$ 20 | ResultSubAbilities$ 1-9:Low,10-20:High\n\
SVar:Low:DB$ Pump | SubAbility$ Schedule | SpellDescription$ Text.\n\
SVar:High:DB$ ChangeZone | Defined$ Remembered | Origin$ Exile | Destination$ Battlefield | RememberChanged$ True | ForgetOtherRemembered$ True | SubAbility$ Out\n\
SVar:Out:DB$ ChangeZone | Defined$ Remembered | Origin$ Battlefield | Destination$ Exile | RememberChanged$ True | ForgetOtherRemembered$ True | SubAbility$ Schedule\n\
SVar:Schedule:DB$ DelayedTrigger | RememberObjects$ Remembered | Mode$ Phase | Phase$ End of Turn | Execute$ Return | SubAbility$ Clear | TriggerDescription$ Text.\n\
SVar:Return:DB$ ChangeZone | Defined$ DelayTriggerRememberedLKI | Origin$ Exile | Destination$ Battlefield\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const FOX: &str = "Name:Test Slate Fox\nManaCost:2\nTypes:Creature Fox\nPT:2/2\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Gain | TriggerDescription$ Text.\n\
SVar:Gain:DB$ GainLife | LifeAmount$ 1\nOracle:Text.";
const CAT: &str = "Name:Test Granite Cat\nManaCost:G\nTypes:Creature Cat\nPT:1/1\nOracle:";
const TAKE: &str = "Name:Test Borrowed Cat\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const MAKE: &str = "Name:Test Little Shard\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenScript$ w_1_1_test_chip | TokenOwner$ You | SpellDescription$ Text.\nOracle:Text.";
const TOKEN: (&str, &str) = (
    "w_1_1_test_chip",
    "Name:Test Chip\nManaCost:no cost\nColors:white\nTypes:Creature Golem\nPT:1/1\nOracle:",
);
fn scene(seed: u64) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SPELL, FOX, CAT, TAKE, MAKE], &[TOKEN]),
        seed,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 15);
    }
    sc.turn(A, Step::PostcombatMain);
    sc.card(A, Hand, "Test Echo Vault");
    sc
}
fn cast(s: &mut Script) -> u32 {
    let def = s.st.card_def(s.find(A, Hand, "Test Echo Vault").unwrap());
    let text = rules_text(def).join(" ");
    assert!(
        text.contains("d20") && text.contains("end step") && text.contains("exile"),
        "{text}"
    );
    assert!(
        text.contains("under their owners' control, then exile them again"),
        "{text}"
    );
    s.cast("Test Echo Vault").pass_all();
    s.events
        .iter()
        .find_map(|e| match e {
            Event::DiceRolled { natural, .. } => Some(natural[0]),
            _ => None,
        })
        .unwrap()
}
fn end(s: &mut Script, active: PlayerId) {
    for _ in 0..55 {
        if s.st.turn.active == active && s.st.turn.step == Step::End && s.st.stack.is_empty() {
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
    panic!("no end step");
}
#[test]
fn each_roll_uses_the_current_exiled_group_and_returns_it_under_its_owners() {
    let mut seen = [false; 2];
    for seed in 1287..1310 {
        let mut sc = scene(seed);
        sc.cards(A, Hand, &["Test Borrowed Cat", "Test Little Shard"]);
        let fox = sc.card(A, Battlefield, "Test Slate Fox");
        let cat = sc.card(B, Battlefield, "Test Granite Cat");
        let untouched = sc.card(B, Battlefield, "Test Slate Fox");
        let other = sc.card(A, Exile, "Test Granite Cat");
        let mut s = Script::new(sc.build());
        s.cast("Test Little Shard").pass_all();
        let token = s.find(A, Battlefield, "Test Chip").unwrap();
        s.cast("Test Borrowed Cat").target_object(cat).pass_all();
        assert_eq!(controller_of(&s.st, cat), A);
        let high = cast(&mut s) >= 10;
        seen[usize::from(high)] = true;
        assert_eq!(s.st.stack.len(), usize::from(high));
        assert_eq!(s.find(A, Battlefield, "Test Chip"), Some(token));
        assert_eq!(s.find(B, Battlefield, "Test Slate Fox"), Some(untouched));
        let first = s.find(A, Exile, "Test Slate Fox").unwrap();
        let second = s.find(B, Exile, "Test Granite Cat").unwrap();
        assert_eq!(s.st.delayed.len(), 1);
        let group = &s.st.delayed[0].objects;
        assert_eq!(group.len(), 2);
        assert!(group.contains(&first) && group.contains(&second));
        let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
        let mark = s.events.len();
        for g in [&mut s, &mut copy] {
            end(g, A);
            let returned = g.find(B, Battlefield, "Test Granite Cat").unwrap();
            assert_eq!(controller_of(&g.st, returned), B);
            assert_ne!(returned, cat);
            assert_ne!(g.find(A, Battlefield, "Test Slate Fox").unwrap(), fox);
            assert_eq!(g.find(A, Exile, "Test Granite Cat"), Some(other));
            assert_eq!(g.st.player(A).life, 41 + i32::from(high));
            assert!(g.st.delayed.is_empty());
        }
        assert_eq!(&s.events[mark..], copy.events);
        assert_eq!(s.st.state_hash(), copy.st.state_hash());
        if seen == [true, true] {
            break;
        }
    }
    assert_eq!(seen, [true, true]);
}
#[test]
fn resolving_after_the_end_step_began_waits_and_never_finds_a_new_object() {
    let mut sc = scene(77);
    sc.turn(A, Step::End);
    sc.card(A, Battlefield, "Test Granite Cat");
    let mut s = Script::new(sc.build());
    cast(&mut s);
    let id = s.find(A, Exile, "Test Granite Cat").unwrap();
    let moved = move_object(&mut s.st, id, Graveyard, Top, None);
    let new = move_object(&mut s.st, moved, Exile, Top, None);
    end(&mut s, B);
    assert!(s.st.delayed.is_empty());
    assert_eq!(s.find(A, Exile, "Test Granite Cat"), Some(new));
}
#[test]
fn roll_and_schedule_even_for_an_empty_group() {
    let mut s = Script::new(scene(81).build());
    cast(&mut s);
    assert_eq!(s.st.delayed.len(), 1);
    assert!(s.st.delayed[0].objects.is_empty());
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::End);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
}
#[test]
fn malformed_returns_do_not_compile() {
    for (old, new) in [
        (
            "ForgetOtherRemembered$ True",
            "ForgetOtherRemembered$ False",
        ),
        ("10-20:High", "11-20:High"),
        ("Phase$ End of Turn", "Phase$ Upkeep"),
        ("DelayTriggerRememberedLKI", "Self"),
        ("DB$ Pump", "DB$ Pump | NumAtt$ 1"),
    ] {
        let bad = SPELL.replace(old, new);
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
