//! D-1295. Check the returned creature after all entry choices.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, OptionDesc, PlayerId, layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Mist Walk";
const WALK:&str="Name:Test Mist Walk
ManaCost:0
Types:Sorcery
A:SP$ ChangeZone | ValidTgts$ Creature.YouCtrl | Origin$ Battlefield | Destination$ Exile | RememberTargets$ True | SubAbility$ Back | SpellDescription$ Text.
SVar:Back:DB$ ChangeZone | Defined$ Remembered | Origin$ Exile | Destination$ Battlefield | RememberChanged$ True | ForgetOtherRemembered$ True | SubAbility$ Reward
SVar:Reward:DB$ Draw | Defined$ You | ConditionDefined$ Remembered | ConditionPresent$ Bird,Cat,Rat | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
Oracle:Exile target creature you control, then return it. If it is a Bird, Cat, or Rat, draw a card.";
const RAVEN: &str = "Name:Test Wing\nManaCost:0\nTypes:Creature Bird Cat\nPT:2/3\nOracle:";
const RAT: &str = "Name:Test Tail\nManaCost:0\nTypes:Creature Rat\nPT:1/1\nOracle:";
const GLASS: &str = "Name:Test Glass\nManaCost:0\nTypes:Creature Shapeshifter\nPT:2/2\nK:ETBReplacement:Copy:Pick:Optional\nSVar:Pick:DB$ Clone | Choices$ Creature.Other | SpellDescription$ Text.\nOracle:Text.";
const MIRROR: &str = "Name:Test Reflection\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Fern Fox\nManaCost:0\nTypes:Creature Fox\nPT:3/4\nOracle:";
const TAKE: &str = "Name:Test Keep\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[WALK, RAVEN, RAT, GLASS, MIRROR, FOX, TAKE], &[]),
        1295,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.card(A, Hand, NAME);
    sc
}
#[test]
fn any_matching_type_draws_exactly_once() {
    for (name, draws) in [("Test Wing", 1), ("Test Tail", 1), ("Test Fern Fox", 0)] {
        let mut sc = scene();
        let original = sc.card(A, Battlefield, name);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
        assert!(
            text.contains("a Bird, a Cat or a Rat") && text.contains("draw a card"),
            "{text}"
        );
        s.cast(NAME).target_object(original).pass_all();
        assert_ne!(s.find(A, Battlefield, name).unwrap(), original);
        assert_eq!(s.st.zones.hands[0].len(), draws, "{name}");
        assert!(s.st.zones.exile.is_empty());
        s.st.check_invariants().unwrap();
    }
}
#[test]
fn the_owner_gets_the_card_back_and_the_spell_controller_draws() {
    let mut sc = scene();
    let tail = sc.card(B, Battlefield, "Test Tail");
    sc.card(A, Hand, "Test Keep");
    let mut s = Script::new(sc.build());
    s.cast("Test Keep")
        .target_object(tail)
        .pass_all()
        .cast(NAME)
        .target_object(tail)
        .pass_all();
    let returned = s.find(B, Battlefield, "Test Tail").unwrap();
    assert_eq!(chars(&s.st, returned).controller, B);
    assert_eq!(s.st.zones.hands[0].len(), 1);
    assert!(s.st.zones.hands[1].is_empty());
}
#[test]
fn an_exiled_token_cannot_return_or_earn_a_draw() {
    let mut sc = scene();
    let tail = sc.card(B, Battlefield, "Test Tail");
    sc.card(A, Hand, "Test Reflection");
    let mut s = Script::new(sc.build());
    s.cast("Test Reflection").target_object(tail).pass_all();
    let token =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .find(|&id| s.st.object(id).is_token)
            .unwrap();
    s.cast(NAME).target_object(token).pass_all();
    assert!(!s.st.objects.contains_key(&token));
    assert!(s.st.zones.hands[0].is_empty());
    assert!(s.st.zones.exile.is_empty());
    assert_eq!(s.st.zones.battlefield.as_slice(), &[tail]);
}
#[test]
fn a_copy_uses_the_new_type_after_the_entry_choice_even_across_a_save() {
    for become_bird in [false, true] {
        let mut sc = scene();
        let wing = sc.card(B, Battlefield, "Test Wing");
        let fox = sc.card(B, Battlefield, "Test Fern Fox");
        sc.card(A, Hand, "Test Glass");
        let (before, after) = if become_bird {
            (fox, wing)
        } else {
            (wing, fox)
        };
        let mut s = Script::new(sc.build());
        s.cast("Test Glass")
            .pass_all()
            .pick("before", |_, o| *o == OptionDesc::Card { card: before });
        let glass = s.find(A, Battlefield, "Test Glass").unwrap();
        assert_eq!(chars(&s.st, glass).has_subtype("Bird"), !become_bird);
        s.cast(NAME).target_object(glass).pass_all();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pick("after", |_, o| *o == OptionDesc::Card { card: after });
            let returned = g.find(A, Battlefield, "Test Glass").unwrap();
            assert_eq!(chars(&g.st, returned).has_subtype("Bird"), become_bird);
            assert_eq!(g.st.zones.hands[0].len(), usize::from(become_bird));
            g.st.check_invariants().unwrap();
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn reject_different_follow_ups() {
    for bad in [
        WALK.replace("Bird,Cat,Rat", "Bird,Cat.Even"),
        WALK.replace("Bird,Cat,Rat", "Bird,Bird"),
        WALK.replace("Defined$ You", "Defined$ Opponent"),
        WALK.replace("RememberChanged$ True", "RememberChanged$ False"),
        WALK.replace(
            "Destination$ Battlefield",
            "Destination$ Battlefield | GainControl$ True",
        ),
        WALK.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
