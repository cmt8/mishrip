//! D-1334. One delayed return for each graveyard move replaced by the spell.
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Exile, Graveyard, Hand};
use engine_core::{GameConfig, OptionDesc, PlayerId, Primitive, Response};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SAFE: &str = "Name:Test Hideout\nManaCost:0\nTypes:Instant\n\
A:SP$ Effect | ReplacementEffects$ Save | SpellDescription$ Text.\n\
SVar:Save:Event$ Moved | ValidCard$ Permanent.YouCtrl | Origin$ Battlefield | Destination$ Graveyard | ReplaceWith$ Shelter | Description$ Text.\n\
SVar:Shelter:DB$ ChangeZone | Defined$ ReplacedCard | Origin$ All | Destination$ Exile | SubAbility$ Wait\n\
SVar:Wait:DB$ DelayedTrigger | RememberObjects$ ReplacedCard | Mode$ Phase | Phase$ End of Turn | Execute$ Restore | TriggerDescription$ Text.\n\
SVar:Restore:DB$ ChangeZone | Defined$ DelayTriggerRemembered | Destination$ Battlefield\nOracle:Text.";
const FALL: &str = "Name:Test Landslide\nManaCost:0\nTypes:Instant\nA:SP$ DestroyAll | ValidCards$ Permanent.nonLand | SpellDescription$ Text.\nOracle:Text.";
const BAT: &str = "Name:Test Scar Bat\nManaCost:B\nTypes:Creature Bat\nPT:1/1\nOracle:";
const TENT: &str = "Name:Test Small Tent\nManaCost:1\nTypes:Artifact\nOracle:";
const GATE: &str = "Name:Test Open Door\nManaCost:1\nTypes:Enchantment\n\
R:Event$ Moved | ActiveZones$ Battlefield | Origin$ Battlefield | Destination$ Graveyard | ValidLKI$ Creature | ReplaceWith$ Void | Description$ Text.\n\
SVar:Void:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";

fn setup(step: Step) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SAFE, FALL, BAT, TENT, GATE, CAT], &[]),
        1334,
    );
    for seat in [A, B] {
        sc.library(seat, "Forest", 14);
    }
    sc.cards(A, Hand, &["Test Hideout", "Test Landslide"]);
    sc.turn(A, step);
    sc
}

fn cast_both(s: &mut Script) {
    s.cast("Test Hideout").pay().pass_all();
    assert!(s.st.delayed.is_empty());
    s.cast("Test Landslide").pay().pass_all();
}

fn next_turn(s: &mut Script) {
    let current = s.st.turn.turn_number;
    for _ in 0..100 {
        if s.st.turn.turn_number != current {
            return;
        }
        match s.decision().prim {
            Primitive::Order => {
                s.respond(Response::Order((0..s.options().len()).collect()));
            }
            _ => {
                s.pass();
            }
        }
    }
    panic!("No new turn");
}

#[test]
fn a_spell_protects_only_permanents_currently_controlled_and_returns_each_to_its_owner() {
    let mut sc = setup(Step::PrecombatMain);
    let borrowed = sc.card(B, Battlefield, "Test Scar Bat");
    sc.st.objects.get_mut(&borrowed).unwrap().controller = A;
    sc.card(A, Battlefield, "Test Small Tent");
    sc.card(B, Battlefield, "Test Small Tent");
    let mut s = Script::new(sc.build());
    cast_both(&mut s);
    let bat = s.find(B, Exile, "Test Scar Bat").unwrap();
    let tent = s.find(A, Exile, "Test Small Tent").unwrap();
    assert!(s.find(B, Graveyard, "Test Small Tent").is_some());
    assert_eq!(s.st.delayed.len(), 2);
    for id in [tent, bat] {
        assert!(
            s.st.delayed
                .iter()
                .any(|d| d.controller == A && d.objects == [id])
        );
    }
    let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
    next_turn(&mut s);
    assert!(s.st.delayed.is_empty());
    let returned = s.find(B, Battlefield, "Test Scar Bat").unwrap();
    assert_ne!(returned, borrowed);
    assert_eq!(s.st.object(returned).controller, B);
    assert!(s.find(A, Battlefield, "Test Small Tent").is_some());
}

#[test]
fn an_end_step_departure_waits_through_cleanup_for_the_next_end_step() {
    let mut sc = setup(Step::End);
    sc.card(A, Battlefield, "Test Scar Bat");
    let mut s = Script::new(sc.build());
    cast_both(&mut s);
    next_turn(&mut s);
    assert!(s.st.lasting.is_empty());
    assert_eq!(s.st.delayed.len(), 1);
    assert!(s.find(A, Exile, "Test Scar Bat").is_some());
    next_turn(&mut s);
    assert!(s.find(A, Battlefield, "Test Scar Bat").is_some());
}

#[test]
fn returning_to_exile_creates_an_unrelated_object() {
    let mut sc = setup(Step::PrecombatMain);
    sc.card(A, Battlefield, "Test Scar Bat");
    let mut s = Script::new(sc.build());
    cast_both(&mut s);
    let card = s.find(A, Exile, "Test Scar Bat").unwrap();
    for dest in [Hand, Exile] {
        let id = if dest == Hand {
            card
        } else {
            s.find(A, Hand, "Test Scar Bat").unwrap()
        };
        engine_core::actions::move_object(
            &mut s.st,
            id,
            dest,
            engine_core::zones::LibraryPosition::Top,
            None,
        );
    }
    next_turn(&mut s);
    assert!(s.find(A, Exile, "Test Scar Bat").is_some());
    assert!(s.find(A, Battlefield, "Test Scar Bat").is_none());
}

#[test]
fn choosing_a_different_replacement_does_not_schedule_a_return() {
    let mut sc = setup(Step::PrecombatMain);
    let gate = sc.card(B, Battlefield, "Test Open Door");
    sc.card(A, Battlefield, "Test Scar Bat");
    let mut s = Script::new(sc.build());
    cast_both(&mut s);
    s.pick(
        "other replacement",
        |_, o| matches!(o,OptionDesc::Replacement{source,..}if *source==gate),
    );
    assert!(s.st.delayed.is_empty());
    next_turn(&mut s);
    assert!(s.find(A, Exile, "Test Scar Bat").is_some());
}

#[test]
fn unsupported_destinations_qualifications_and_delays_are_blocked() {
    for (old, new) in [
        ("Permanent.YouCtrl", "Creature.OppCtrl"),
        ("RememberObjects$ ReplacedCard", "RememberObjects$ Self"),
        ("Phase$ End of Turn", "Phase$ Upkeep"),
        ("Destination$ Exile", "Destination$ Hand"),
        (
            "Destination$ Battlefield",
            "Destination$ Battlefield | GainControl$ True",
        ),
        ("Origin$ Battlefield", "Origin$ All"),
    ] {
        assert!(
            !forge_test_blockers(&SAFE.replace(old, new)).is_empty(),
            "{old}"
        );
    }
}

const CAT: &str =
    "Name:Test Garden Cat\nManaCost:2\nTypes:Creature Cat\nPT:3/3\nK:Mutate:1\nOracle:Text.";

#[test]
fn one_departure_returns_each_card_component_but_never_a_token() {
    for token in [false, true] {
        let mut sc = setup(Step::PrecombatMain);
        let bat = sc.card(A, Battlefield, "Test Scar Bat");
        sc.st.objects.get_mut(&bat).unwrap().is_token = token;
        sc.card(A, Battlefield, "Forest");
        sc.card(A, Hand, "Test Garden Cat");
        let mut s = Script::new(sc.build());
        s.cast_with("Test Garden Cat")
            .target_object(bat)
            .pay()
            .pass_all();
        s.pick("merge below", |_, o| {
            *o == OptionDesc::Mutate { above: false }
        });
        cast_both(&mut s);
        if s.decision().prim == Primitive::Order {
            s.st = load_json(&save_json(&s.st)).unwrap();
            s.respond(Response::Order(vec![1, 0]));
        }
        assert_eq!(s.st.delayed.len(), 1);
        assert_eq!(s.st.delayed[0].objects.len(), if token { 1 } else { 2 });
        next_turn(&mut s);
        assert!(s.find(A, Battlefield, "Test Garden Cat").is_some());
        assert_eq!(s.find(A, Battlefield, "Test Scar Bat").is_some(), !token);
    }
}

#[test]
fn even_a_token_with_no_returnable_card_creates_a_trigger() {
    let mut sc = setup(Step::PrecombatMain);
    let bat = sc.card(A, Battlefield, "Test Scar Bat");
    sc.st.objects.get_mut(&bat).unwrap().is_token = true;
    let mut s = Script::new(sc.build());
    cast_both(&mut s);
    assert_eq!(s.st.delayed.len(), 1);
    assert!(s.st.delayed[0].objects.is_empty());
    next_turn(&mut s);
    assert!(s.find(A, Battlefield, "Test Scar Bat").is_none());
}
