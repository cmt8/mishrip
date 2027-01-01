//! D-2724. See docs/rules-notes/d2724-card-type-exclusions.md.
use card_model::{CardType, Chosen, NontraditionalType, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, layers::chars, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GUIDE: &str = "Test Reed Guide";
const STAMP:&str="Name:Test Reed Guide
ManaCost:0
Types:Creature Elf
PT:1/2
K:ETBReplacement:Other:Choose
SVar:Choose:DB$ ChooseType | Defined$ You | Type$ Card | InvalidTypes$ Creature,Land | SpellDescription$ Text.
S:Mode$ ReduceCost | ValidCard$ Card.ChosenType | Type$ Spell | Activator$ You | Amount$ 1 | Description$ Text.
A:AB$ ChangeZone | Cost$ 0 | Origin$ Battlefield | Destination$ Exile | SubAbility$ Later | RememberChanged$ True | SpellDescription$ Text.
SVar:Later:DB$ DelayedTrigger | Mode$ Phase | RememberObjects$ Remembered | Phase$ End of Turn | Execute$ Home | TriggerDescription$ Text. | SubAbility$ Done
SVar:Home:DB$ ChangeZone | Defined$ DelayTriggerRememberedLKI | Origin$ Exile | Destination$ Battlefield
SVar:Done:DB$ Cleanup | ClearRemembered$ True
Oracle:As this enters, choose a card type other than creature or land. Reduce the chosen type by one.";
const FOX: &str = "Name:Test Reed Fox\nManaCost:1\nTypes:Artifact Creature Fox\nPT:1/1\nOracle:";
const LAMP: &str = "Name:Test Reed Lamp\nManaCost:U\nTypes:Artifact\nOracle:";
const SONG: &str = "Name:Test Reed Song\nManaCost:1\nTypes:Kindred Instant Fox\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const STONE: &str = "Name:Test Reed Pebble\nManaCost:1\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";

fn enter() -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[STAMP, FOX, LAMP, SONG, STONE], &[]),
        2724,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
        sc.cards(p, Hand, &["Test Reed Song", "Test Reed Pebble"]);
    }
    sc.cards(A, Hand, &[GUIDE, "Test Reed Lamp", "Test Reed Fox"]);
    let mut s = Script::new(sc.build());
    s.cast(GUIDE).pass_all();
    assert!(matches!(s.kind(), ChoiceKind::Choose { .. }));
    assert!(s.find(A, Battlefield, GUIDE).is_none());
    s
}

fn choose(s: &mut Script, kind: CardType) {
    s.pick("type", |_, o| o == &OptionDesc::CardType { kind });
}
#[test]
fn offer_every_other_type_and_save_an_unusual_choice() {
    let mut s = enter();
    assert_eq!(s.options().len(), 13);
    for kind in [CardType::Land, CardType::Creature] {
        assert!(!s.options().contains(&OptionDesc::CardType { kind }));
    }
    for kind in [CardType::Battle, CardType::Kindred, CardType::Planeswalker] {
        assert!(s.options().contains(&OptionDesc::CardType { kind }));
    }
    assert_eq!(
        s.options()
            .iter()
            .filter(|o| matches!(o, OptionDesc::NontraditionalType { .. }))
            .count(),
        6
    );
    let mut resumed = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut resumed] {
        let kind = NontraditionalType::Scheme;
        g.pick("scheme", |_, o| {
            o == &OptionDesc::NontraditionalType { kind }
        });
        let id = g.find(A, Battlefield, GUIDE).unwrap();
        let text = rules_text(g.st.card_def(id)).join(" ");
        assert!(
            text.contains("choose a card type other than creature or land"),
            "{text}"
        );
        assert_eq!(
            player_view(&g.st, B)
                .battlefield
                .iter()
                .find(|o| o.id == id)
                .unwrap()
                .chosen,
            [Chosen::NontraditionalType(kind)]
        );
        assert!(!g.can_cast("Test Reed Fox"));
        assert!(!g.can_cast("Test Reed Song"));
    }
    assert_eq!(s.st.state_hash(), resumed.st.state_hash());
}

#[test]
fn discount_generic_mana_on_an_artifact_creature_without_changing_its_value() {
    let mut s = enter();
    choose(&mut s, CardType::Artifact);
    assert!(!s.can_cast("Test Reed Lamp"));
    assert!(!s.can_cast("Test Reed Song"));
    s.cast("Test Reed Fox").pass_all();
    let fox = s.find(A, Battlefield, "Test Reed Fox").unwrap();
    assert_eq!(chars(&s.st, fox).mana_value(), 1);
}

#[test]
fn exile_suspends_the_discount_and_reentry_chooses_anew() {
    let mut s = enter();
    choose(&mut s, CardType::Instant);
    let old = s.find(A, Battlefield, GUIDE).unwrap();
    assert!(s.can_cast("Test Reed Pebble"));
    s.activate(GUIDE).pay().pass_all();
    assert!(s.find(A, Exile, GUIDE).is_some());
    assert!(!s.can_cast("Test Reed Pebble"));
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::End);
    s.pass_all();
    choose(&mut s, CardType::Kindred);
    assert_ne!(old, s.find(A, Battlefield, GUIDE).unwrap());
    assert!(!s.can_cast("Test Reed Pebble"));
    assert!(s.can_cast("Test Reed Song"));
    s.pass();
    assert!(!s.can_cast("Test Reed Song"));
}

#[test]
fn malformed_or_conflicting_exclusions_stay_blocked() {
    for bad in [
        STAMP.replace(
            "InvalidTypes$ Creature,Land",
            "InvalidTypes$ Creature,Creature",
        ),
        STAMP.replace("InvalidTypes$ Creature,Land", "InvalidTypes$ Creature,Fox"),
        STAMP.replace("InvalidTypes$", "ValidTypes$ Artifact | InvalidTypes$"),
        STAMP.replace("Defined$ You", "Defined$ Opponent"),
        STAMP.replace(
            "choose a card type other than creature or land",
            "choose a permanent type",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn an_activation_in_the_end_step_waits_for_the_next_end_step() {
    let mut s = enter();
    choose(&mut s, CardType::Sorcery);
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::End);
    let turn = s.st.turn.turn_number;
    s.activate(GUIDE).pay().pass_all();
    assert!(s.st.stack.is_empty());
    for _ in 0..16 {
        if !s.st.stack.is_empty() {
            break;
        }
        s.pass_all();
    }
    assert_eq!(s.st.turn.turn_number, turn + 1);
    assert_eq!(s.st.turn.step, Step::End);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    choose(&mut s, CardType::Battle);
    assert!(s.find(A, Battlefield, GUIDE).is_some());
}
