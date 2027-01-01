//! D-2245. See docs/rules-notes/d2245-graveyard-or-exiled-flashback.md.
use card_model::{FaceDown, describe::rules_text};
use engine_core::{
    Event, GameConfig, ObjectId, OptionDesc, PlayerId, mana::ManaType::Green, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);

const RETURN: &str = "Name:Test Briar Return\nManaCost:0\nTypes:Sorcery\nK:Flashback:0\n\
A:SP$ ChangeZone | Origin$ Graveyard,Exile | Destination$ Hand | ValidTgts$ Instant.inZoneGraveyard+YouCtrl,Sorcery.inZoneGraveyard+YouCtrl,Card.withFlashback+inZoneExile+YouCtrl | SubAbility$ Gift | SpellDescription$ Text.\n\
SVar:Gift:DB$ Mana | Produced$ G | Amount$ 1\nOracle:Text.";
const ECHO: &str = "Name:Test Briar Echo\nManaCost:0\nTypes:Instant\nK:Flashback:G\n\
A:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const SONG: &str = "Name:Test Briar Song\nManaCost:G\nTypes:Sorcery\nK:Harmonize:2 G\n\
A:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const MOVE: &str = "Name:Test Briar Move\nManaCost:0\nTypes:Instant\n\
A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const GRANT: &str = "Name:Test Briar Gift\nManaCost:0\nTypes:Instant\n\
A:SP$ Pump | ValidTgts$ Instant.YouOwn,Sorcery.YouOwn | TgtZone$ Graveyard | KW$ Flashback | PumpZone$ Graveyard | SpellDescription$ Text.\nOracle:Text.";

fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[RETURN, ECHO, SONG, MOVE, GRANT], &[]),
        2245,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 7);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}

fn offered(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::Target {target:Target::Object(t)} if *t==id))
}

fn mana(s: &Script) -> usize {
    s.count(|e| {
        matches!(
            e,
            Event::ManaAdded {
                player: A,
                mana: Green,
                ..
            }
        )
    })
}

#[test]
fn one_choice_spans_owned_graveyard_spells_and_owned_face_up_flashback_cards() {
    let mut sc = setup();
    let source = sc.card(A, Hand, "Test Briar Return");
    let instant = sc.card(A, Graveyard, "Test Briar Move");
    let sorcery = sc.card(A, Graveyard, "Test Briar Song");
    let exile = sc.card(A, Exile, "Test Briar Echo");
    let hidden = sc.card(A, Exile, "Test Briar Echo");
    let wrong = [
        hidden,
        sc.card(B, Graveyard, "Test Briar Move"),
        sc.card(B, Exile, "Test Briar Echo"),
        sc.card(A, Exile, "Test Briar Move"),
        sc.card(A, Exile, "Test Briar Song"),
        sc.card(A, Graveyard, "Forest"),
        sc.card(A, Hand, "Test Briar Echo"),
    ];
    let mut st = sc.build();
    st.objects.get_mut(&hidden).unwrap().face_down = Some(FaceDown::Exiled);
    let mut s = Script::new(st);
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("in your graveyard") && text.contains("in exile with flashback"),
        "{text}"
    );
    s.cast("Test Briar Return");
    for id in [instant, sorcery, exile] {
        assert!(offered(&s, id));
    }
    for id in wrong {
        assert!(!offered(&s, id));
    }
    s.target_object(sorcery).pay().pass_all();
    assert!(s.find(A, Hand, "Test Briar Song").is_some());
    assert_eq!(mana(&s), 1);
}

#[test]
fn an_exiled_card_alone_enables_casting_and_returns_after_reload() {
    let mut sc = setup();
    sc.card(A, Hand, "Test Briar Return");
    let exile = sc.card(A, Exile, "Test Briar Echo");
    let mut s = Script::new(sc.build());
    s.cast("Test Briar Return").target_object(exile).pay();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert!(g.find(A, Hand, "Test Briar Echo").is_some());
        assert!(g.st.zones.exile.is_empty());
        assert_eq!(mana(g), 1);
    }
}

#[test]
fn a_card_which_changed_to_the_other_eligible_zone_is_a_new_object() {
    let mut sc = setup();
    sc.card(A, Graveyard, "Test Briar Return");
    sc.card(A, Hand, "Test Briar Move");
    let target = sc.card(A, Graveyard, "Test Briar Echo");
    let mut s = Script::new(sc.build());
    s.cast_with("Test Briar Return").target_object(target).pay();
    s.cast("Test Briar Move")
        .target_object(target)
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.find(A, Exile, "Test Briar Echo").is_some());
    assert!(s.find(A, Exile, "Test Briar Return").is_some());
    assert_eq!(mana(&s), 0);
}

#[test]
fn a_graveyard_grant_does_not_travel_to_exile() {
    let mut sc = setup();
    sc.cards(A, Hand, &["Test Briar Return", "Test Briar Gift"]);
    let target = sc.card(A, Graveyard, "Test Briar Move");
    let land = sc.card(B, Graveyard, "Forest");
    let mut s = Script::new(sc.build());
    s.cast("Test Briar Gift")
        .target_object(target)
        .pay()
        .pass_all();
    s.cast_with("Test Briar Move")
        .target_object(land)
        .pay()
        .pass_all();
    let exile = s.find(A, Exile, "Test Briar Move").unwrap();
    let grave = s.find(A, Graveyard, "Test Briar Gift").unwrap();
    s.cast("Test Briar Return");
    assert!(!offered(&s, exile));
    s.target_object(grave).pay().pass_all();
    assert_eq!(mana(&s), 1);
}

#[test]
fn other_origins_qualifications_and_target_counts_stay_blocked() {
    for bad in [
        RETURN.replace("Graveyard,Exile", "Graveyard"),
        RETURN.replace("Destination$ Hand", "Destination$ Battlefield"),
        RETURN.replace("withFlashback+", ""),
        RETURN.replace("Exile+YouCtrl", "Exile+OppCtrl"),
        RETURN.replace("SubAbility$ Gift", "TargetMin$ 0 | SubAbility$ Gift"),
        RETURN.replace("SubAbility$ Gift", "TargetMax$ 2 | SubAbility$ Gift"),
        RETURN.replace(
            "SubAbility$ Gift",
            "FutureConstraint$ True | SubAbility$ Gift",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
