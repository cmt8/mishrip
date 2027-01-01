//! D-1210. Invented selection from a newly exiled public group.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response,
    layers::controller_of, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Flood Kite";
const KITE: &str = "Name:Test Flood Kite\nManaCost:3 U\nTypes:Creature Bird\nPT:2/3\n\
 T:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | CombatDamage$ True | Execute$ Wash | TriggerZones$ Battlefield\n\
 SVar:Wash:DB$ Dig | Defined$ TriggeredTarget | DigNum$ 3 | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ Rescue\n\
 SVar:Rescue:DB$ ChooseCard | Amount$ 1 | Mandatory$ True | Defined$ You | Choices$ Creature.IsRemembered | ChoiceZone$ Exile | ChoiceTitle$ Select a visitor | SubAbility$ Arrive\n\
 SVar:Arrive:DB$ ChangeZone | Origin$ Exile | Destination$ Battlefield | GainControl$ True | Defined$ ChosenCard | SubAbility$ Clear\n\
 SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Put your chosen guest onto the battlefield under your control.";
const FOX: &str = "Name:Test Flood Fox\nManaCost:4 R\nTypes:Creature Fox\nPT:3/2\nOracle:";
const RAM: &str = "Name:Test Flood Ram\nManaCost:2\nTypes:Creature Sheep\nPT:1/2\nOracle:";
const LAMP: &str = "Name:Test Flood Lamp\nManaCost:1\nTypes:Artifact\nOracle:";
const VEIL: &str =
    "Name:Test Flood Veil\nManaCost:3\nTypes:Enchantment Aura\nK:Enchant:Land\nOracle:Enchant land";
const STORM: &str = "Name:Test Flood Storm\nManaCost:2\nTypes:Enchantment\nOracle:";
const WIND: &str = "Name:Test Flood Wind\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature\nOracle:Text.";

fn scene(kite: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[kite, FOX, RAM, LAMP, WIND, VEIL, STORM], &[]),
        1210,
    );
    sc.turn(A, Step::BeginningOfCombat);
    sc.card(A, Battlefield, NAME);
    sc.card(A, Hand, "Test Flood Wind");
    sc.library(A, "Forest", 6);
    sc.library(C, "Island", 4);
    sc
}
fn hit(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    s.pass_all().pick("hit B", |_, o| {
        matches!(o, OptionDesc::Attack { defender: B, .. })
    });
    for _ in 0..16 {
        if !s.st.stack.is_empty() {
            break;
        }
        s.pass();
    }
    assert_eq!(s.st.player(B).life, 38);
    assert_eq!(s.st.stack.len(), 1);
    s
}

#[test]
fn cr_400_7j_choose_from_this_group_after_source_departure() {
    let mut sc = scene(KITE);
    let old = sc.card(B, Exile, "Test Flood Ram");
    sc.card(C, Exile, "Test Flood Fox");
    sc.cards(
        B,
        Library,
        &[
            "Test Flood Fox",
            "Test Flood Ram",
            "Test Flood Lamp",
            "Test Flood Fox",
        ],
    );
    let mut s = hit(sc);
    let text = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap())).join(" ");
    assert!(
        text.contains("top three cards of that player's library")
            && text.contains("under your control"),
        "{text}"
    );
    s.cast("Test Flood Wind").target(NAME).pass_all().pass_all();
    assert!(s.find(A, Graveyard, NAME).is_some());
    assert_eq!(
        s.kind(),
        ChoiceKind::ChooseFrom {
            owner: B,
            zone: Exile
        }
    );
    assert_eq!(s.who(), A);
    assert_eq!(s.options().len(), 2);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    assert!(!s.options().contains(&OptionDesc::Card { card: old }));
    let before = s.st.state_hash();
    assert!(engine_core::step(&mut s.st, Response::Pick(vec![])).is_err());
    assert_eq!(s.st.state_hash(), before);
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        g.pick(
            "new visitor",
            |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)=="Test Flood Fox"),
        );
        let guest = g.find(B, Battlefield, "Test Flood Fox").unwrap();
        assert_eq!(controller_of(&g.st, guest), A);
        assert_eq!(g.st.object(old).zone, Exile);
        assert_eq!(g.st.zones.exile.len(), 4);
        assert_eq!(g.st.zones.list(Library, B).len(), 1);
        assert_eq!(g.st.zones.list(Library, C).len(), 4);
        assert_eq!(g.count(|e| matches!(e, Event::SearchedLibrary { .. })), 0);
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}

#[test]
fn cr_609_3_a_short_library_can_give_zero_or_one_eligible_card() {
    for matching in [false, true] {
        let mut sc = scene(KITE);
        sc.card(B, Library, "Forest");
        if matching {
            sc.card(B, Library, "Test Flood Ram");
        }
        let mut s = hit(sc);
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.st.zones.list(Library, B).is_empty());
        assert_eq!(s.st.zones.exile.len(), 1);
        assert_eq!(s.find(B, Battlefield, "Test Flood Ram").is_some(), matching);
        assert_eq!(s.count(|e| matches!(e, Event::SpellCast { .. })), 0);
    }
}

#[test]
fn cr_110_2a_an_artifact_filter_uses_the_effect_controller_too() {
    let mut sc = scene(&KITE.replace("Creature.IsRemembered", "Artifact.IsRemembered"));
    sc.cards(B, Library, &["Test Flood Fox", "Test Flood Lamp"]);
    let mut s = hit(sc);
    s.pass_all();
    let lamp = s.find(B, Battlefield, "Test Flood Lamp").unwrap();
    assert_eq!(controller_of(&s.st, lamp), A);
    assert!(s.find(B, Exile, "Test Flood Fox").is_some());
}

#[test]
fn reject_a_different_pool_picker_controller_or_destination() {
    for bad in [
        KITE.replace("ChoiceZone$ Exile", "ChoiceZone$ Graveyard"),
        KITE.replace("Defined$ You", "Defined$ Opponent"),
        KITE.replace("GainControl$ True", "GainControl$ False"),
        KITE.replace("Creature.IsRemembered", "Creature"),
        KITE.replace("Creature.IsRemembered", "Sorcery.IsRemembered"),
        KITE.replace("Mandatory$ True", "Mandatory$ False"),
        KITE.replace("Defined$ ChosenCard", "Defined$ Remembered"),
        KITE.replace("Destination$ Battlefield", "Destination$ Hand"),
        KITE.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn cr_303_4f_no_land_means_the_aura_is_not_a_legal_entry_choice() {
    let mut sc = scene(&KITE.replace("Creature.IsRemembered", "Enchantment.IsRemembered"));
    sc.cards(B, Library, &["Test Flood Veil", "Test Flood Storm"]);
    let mut s = hit(sc);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.find(B, Exile, "Test Flood Veil").is_some());
    assert!(s.find(B, Battlefield, "Test Flood Storm").is_some());
}
