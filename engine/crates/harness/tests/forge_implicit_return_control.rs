//! D-1129. A return instruction without an explicit controller.
use card_model::CardType;
use engine_core::{
    GameConfig, PlayerId, layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FRONT: &str = "Test Dusk Bird";
const BIRD:&str="Name:Test Dusk Bird
ManaCost:2
Types:Creature Bird
PT:1/2
A:AB$ SetState | Cost$ 0 | Defined$ Self | Mode$ Transform | SpellDescription$ Text.
AlternateMode:DoubleFaced
Oracle:Text.

ALTERNATE

Name:Test Evening Owl
ManaCost:no cost
Types:Creature Bird
PT:3/4
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self | Execute$ Rise | TriggerDescription$ Text.
SVar:Rise:DB$ ChangeZone | Defined$ TriggeredCard | Origin$ Graveyard | Destination$ Battlefield | Tapped$ True | GainControl$ True
Oracle:When Test Evening Owl dies, return it to the battlefield tapped (front face up).";
const TAKE: &str = "Name:Test Dusk Take\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Dusk End\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const EXILE: &str = "Name:Test Dusk Ash\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
fn setup(extra: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[TAKE, KILL, EXILE, extra], &[]),
        1129,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.cards(
        A,
        Hand,
        &["Test Dusk Take", "Test Dusk End", "Test Dusk Ash"],
    );
    sc
}
#[test]
fn a_stolen_back_face_dies_into_its_owners_graveyard_then_the_thief_returns_the_front() {
    for exile in [false, true] {
        let mut sc = setup(BIRD);
        let old = sc.card(B, Battlefield, FRONT);
        let mut s = Script::new(sc.build());
        s.cast("Test Dusk Take").target_object(old).pay().pass_all();
        s.activate(FRONT).pay().pass_all();
        assert_eq!(chars(&s.st, old).name, "Test Evening Owl");
        s.cast("Test Dusk End").target_object(old).pay().pass_all();
        let grave = s.find(B, Graveyard, FRONT).unwrap();
        assert_eq!(s.st.stack.len(), 1);
        assert_eq!(s.st.stack[0].controller, A);
        if exile {
            s.cast("Test Dusk Ash")
                .target_object(grave)
                .pay()
                .pass_all();
        }
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for game in [&mut s, &mut saved] {
            game.pass_all();
            if exile {
                assert!(game.find(B, Exile, FRONT).is_some());
                assert!(game.find(B, Battlefield, FRONT).is_none());
            } else {
                let new = game.find(B, Battlefield, FRONT).unwrap();
                assert_ne!(new, old);
                let c = chars(&game.st, new);
                assert_eq!(c.controller, A);
                assert_eq!(c.name, FRONT);
                assert_eq!(c.power, Some(1));
                assert!(game.st.object(new).tapped);
            }
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn plural_self_reference_preserves_the_trigger_controller_and_entry_changes() {
    let crew = "Name:Test Dusk Crew\nManaCost:3\nTypes:Creature Human\nPT:2/2\n\
        T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self+Creature | Execute$ Restore | TriggerDescription$ Text.\n\
        SVar:Restore:DB$ ChangeZone | Defined$ TriggeredNewCardLKICopy | Origin$ Graveyard | Destination$ Battlefield | StaticEffect$ Stone | GainControl$ True\n\
        SVar:Stone:Mode$ Continuous | Affected$ Card.IsRemembered | AddType$ Artifact | RemoveCardTypes$ True\n\
        Oracle:When Test Dusk Crew die, if they were a creature, return them to the battlefield. They're an artifact.";
    let mut sc = setup(crew);
    let old = sc.card(B, Battlefield, "Test Dusk Crew");
    sc.card(A, Hand, "Test Dusk End");
    let mut s = Script::new(sc.build());
    s.cast("Test Dusk Take")
        .target_object(old)
        .pay()
        .pass_all()
        .cast("Test Dusk End")
        .target_object(old)
        .pay()
        .pass_all()
        .pass_all();
    let new = s.find(B, Battlefield, "Test Dusk Crew").unwrap();
    assert_eq!(chars(&s.st, new).controller, A);
    assert_eq!(chars(&s.st, new).card_types, [CardType::Artifact]);
    s.cast("Test Dusk End").target_object(new).pay().pass_all();
    assert!(s.st.stack.is_empty());
}
#[test]
fn default_control_on_a_return_from_your_graveyard_does_not_expand_the_target_pool() {
    let recall = "Name:Test Dusk Recall\nManaCost:0\nTypes:Instant\n\
        A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Creature.YouOwn | GainControl$ True | SubAbility$ Hurt | SpellDescription$ Text.\n\
        SVar:Hurt:DB$ LoseLife | LifeAmount$ X\nSVar:X:Targeted$CardManaCost\n\
        Oracle:Return target creature card from your graveyard to the battlefield. You lose life equal to its mana value.";
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[BIRD, recall], &[]),
        1129,
    );
    sc.turn(A, Step::PrecombatMain);
    let own = sc.card(A, Graveyard, FRONT);
    sc.card(B, Graveyard, FRONT);
    sc.card(A, Hand, "Test Dusk Recall");
    let mut s = Script::new(sc.build());
    s.cast("Test Dusk Recall");
    assert_eq!(s.options().len(), 1);
    s.target_object(own).pay().pass_all();
    assert!(s.find(A, Battlefield, FRONT).is_some());
    assert!(s.find(B, Graveyard, FRONT).is_some());
    assert_eq!(s.st.player(A).life, 18);
    assert!(!forge_test_blockers(&recall.replace("Creature.YouOwn", "Creature")).is_empty());
    assert!(
        !forge_test_blockers(&recall.replace(
            "to the battlefield.",
            "to the battlefield under its owner's control."
        ))
        .is_empty()
    );
}

// D-1365. The front and final chapter have different controllers for entry.
const TALE:&str="Name:Test Twilight Fox
ManaCost:2
Types:Creature Fox
PT:2/2
A:AB$ ChangeZone | Cost$ 0 | Origin$ Battlefield | Destination$ Exile | RememberChanged$ True | SubAbility$ Read | SpellDescription$ Text.
SVar:Read:DB$ ChangeZone | Defined$ Remembered | Origin$ Exile | Destination$ Battlefield | Transformed$ True | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
AlternateMode:DoubleFaced
Oracle:Exile this creature, then return it to the battlefield transformed under its owner's control.

ALTERNATE

Name:Test Twilight Tale
ManaCost:no cost
Types:Enchantment Saga
K:Chapter:2:Wake,Rest
SVar:Wake:DB$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.
SVar:Rest:DB$ GainLife | LifeAmount$ 2 | SubAbility$ Away | SpellDescription$ Text.
SVar:Away:DB$ ChangeZone | Origin$ Battlefield | Destination$ Exile | RememberChanged$ True | SubAbility$ Bring
SVar:Bring:DB$ ChangeZone | Defined$ Remembered | Origin$ Exile | Destination$ Battlefield | GainControl$ True | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
Oracle:I — You gain 1 life.\\nII — You gain 2 life. Exile this Saga, then return it to the battlefield (front face up).";
const LORE: &str = "Name:Test Twilight Read\nManaCost:0\nTypes:Instant\nA:SP$ PutCounter | ValidTgts$ Saga | CounterType$ LORE | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Text.";

#[test]
fn a_stolen_saga_returns_under_its_chapter_controller_even_after_another_change_of_control() {
    let take = TAKE.replace("ValidTgts$ Creature", "ValidTgts$ Permanent");
    for remove in [true, false] {
        let mut sc = Scenario::new(
            GameConfig::constructed_1v1(),
            forge_test_catalog(&[TALE, &take, LORE, KILL], &[]),
            1365,
        );
        sc.turn(A, Step::PrecombatMain);
        let front = "Test Twilight Fox";
        let old = sc.card(B, Battlefield, front);
        sc.cards(
            A,
            Hand,
            &["Test Dusk Take", "Test Dusk Take", "Test Twilight Read"],
        );
        sc.cards(B, Hand, &["Test Dusk Take", "Test Dusk End"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Dusk Take").target_object(old).pay().pass_all();
        s.activate(front).pay().pass_all();
        assert_eq!(s.st.stack[0].controller, B);
        s.pass_all();
        let saga = s.st.zones.battlefield[0];
        assert_ne!(saga, old);
        assert_eq!(chars(&s.st, saga).name, "Test Twilight Tale");
        assert_eq!(chars(&s.st, saga).controller, B);
        s.cast("Test Dusk Take")
            .target_object(saga)
            .pay()
            .pass_all();
        s.cast("Test Twilight Read")
            .target_object(saga)
            .pay()
            .pass_all();
        assert_eq!(s.st.stack[0].controller, A);
        s.pass()
            .cast(if remove {
                "Test Dusk End"
            } else {
                "Test Dusk Take"
            })
            .target_object(saga)
            .pay()
            .pass_all();
        if !remove {
            assert_eq!(chars(&s.st, saga).controller, B);
        }
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            assert_eq!(g.st.player(A).life, 22);
            assert_eq!(g.st.player(B).life, 21);
            if remove {
                assert!(g.find(B, Graveyard, front).is_some());
                assert!(g.st.zones.battlefield.is_empty());
            } else {
                let new = g.find(B, Battlefield, front).unwrap();
                assert_ne!(new, saga);
                assert_eq!(chars(&g.st, new).controller, A);
                assert_eq!(chars(&g.st, new).name, front);
            }
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
    assert!(
        !forge_test_blockers(&TALE.replace("(front face up)", "under its owner's control"))
            .is_empty()
    );
}
