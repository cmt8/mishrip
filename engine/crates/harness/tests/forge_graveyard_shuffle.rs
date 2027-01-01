//! D-588. See docs/rules-notes/d588-graveyard-shuffle.md.
use card_model::describe::rules_text;
use engine_core::{
    Event, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const ONE: &str = "Name:Test Returning Owl\nManaCost:0\nTypes:Creature Bird\nPT:2/3\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Graveyard | ValidCard$ Card.Self | Execute$ Return | TriggerDescription$ Text.\n\
 SVar:Return:DB$ ChangeZone | Origin$ Graveyard | Destination$ Library | Shuffle$ True | Defined$ TriggeredCardLKICopy\n\
 Oracle:When Test Returning Owl is put into a graveyard from anywhere, shuffle it into its owner's library.";
const ALL: &str = "Name:Test Returning Lynx\nManaCost:0\nTypes:Creature Cat\nPT:2/3\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Graveyard | ValidCard$ Card.Self | Execute$ Return | TriggerDescription$ Text.\n\
 SVar:Return:DB$ ChangeZoneAll | Defined$ TriggeredCardOwner | ChangeType$ Card | Origin$ Graveyard | Destination$ Library | Shuffle$ True\n\
 Oracle:When Test Returning Lynx is put into a graveyard from anywhere, its owner shuffles their graveyard into their library.";
const OWL: &str = "Test Returning Owl";
const LYNX: &str = "Test Returning Lynx";
const MILL: &str = "Name:Test Mist\nManaCost:0\nTypes:Instant\nA:SP$ Mill | NumCards$ 1 | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Text.";
const DISCARD: &str = "Name:Test Wind\nManaCost:0\nTypes:Instant\nA:SP$ Discard | Defined$ You | Mode$ Random | NumCards$ 1 | SpellDescription$ Text.\nOracle:Discard a card at random.";
const EXILE: &str = "Name:Test Exile\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const DESTROY: &str = "Name:Test Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Loan\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const COUNTER: &str = "Name:Test Hush\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const SCORCH: &str = "Name:Test Coal\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | NumDmg$ 3 | ValidTgts$ Creature | ReplaceDyingDefined$ Targeted | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Echo\nManaCost:0\nTypes:Creature Shapeshifter\nPT:0/0\nK:ETBReplacement:Copy:Pick:Optional\n\
    SVar:Pick:DB$ Clone | Choices$ Creature.Other | SpellDescription$ You may have CARDNAME enter as a copy of any creature on the battlefield.\nOracle:You may have Test Echo enter as a copy of any creature on the battlefield.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                ONE, ALL, MILL, DISCARD, EXILE, DESTROY, TAKE, COUNTER, SCORCH, COPY,
            ],
            &[],
        ),
        588,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 9);
    }
    sc
}
fn resolve(s: &mut Script, owner: PlayerId) {
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.stack[0].controller, owner);
    let before = s.events.len();
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut *s, &mut loaded] {
        g.pass_all();
    }
    assert_eq!(&s.events[before..], loaded.events);
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
    assert_eq!(
        s.count(|e| matches!(e,Event::Shuffled{player} if *player==owner)),
        1
    );
}
#[test]
fn a_stolen_creature_has_its_owner_as_trigger_controller() {
    for (name, all) in [(OWL, false), (LYNX, true)] {
        let mut sc = scene();
        let id = sc.card(B, Battlefield, name);
        sc.card(B, Graveyard, "Island");
        sc.cards(A, Hand, &["Test Loan", "Test Fall", "Test Mist"]);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(text.contains("graveyard from anywhere"), "{text}");
        if all {
            assert!(
                text.contains("its owner shuffles their graveyard into their library"),
                "{text}"
            );
        }
        s.cast("Test Loan").target_object(id).pass_all();
        s.cast("Test Fall").target_object(id).pass_all();
        assert!(s.find(B, Graveyard, name).is_some());
        s.cast("Test Mist").target_player(B).pass_all();
        resolve(&mut s, B);
        assert!(s.find(B, Library, name).is_some());
        assert_eq!(s.st.zones.graveyards[1].len(), if all { 0 } else { 2 });
        assert_eq!(s.st.zones.graveyards[0].len(), 3);
    }
}
#[test]
fn shuffle_even_if_the_card_moved_away_and_the_graveyard_is_empty() {
    for name in [OWL, LYNX] {
        let mut sc = scene();
        sc.card(B, Library, name);
        sc.cards(A, Hand, &["Test Mist", "Test Exile"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Mist").target_player(B).pass_all();
        let card = s.find(B, Graveyard, name).unwrap();
        s.cast("Test Exile").target_object(card).pass_all();
        resolve(&mut s, B);
        assert!(s.find(B, Exile, name).is_some());
        assert_eq!(s.st.zones.libraries[1].len(), 9);
    }
}
#[test]
fn discarding_and_countering_also_create_the_trigger() {
    for counter in [true, false] {
        let mut sc = scene();
        sc.card(A, Hand, OWL);
        sc.card(A, Hand, if counter { "Test Hush" } else { "Test Wind" });
        let mut s = Script::new(sc.build());
        if counter {
            s.cast(OWL).pay();
            let obj = s.st.stack[0].id;
            s.cast("Test Hush").target_object(obj).pass_all();
        } else {
            s.cast("Test Wind").pass_all();
        }
        resolve(&mut s, A);
        assert!(s.find(A, Library, OWL).is_some());
        assert_eq!(s.st.zones.graveyards[0].len(), 1);
    }
}
#[test]
fn replacement_or_losing_a_copy_effect_can_prevent_the_trigger() {
    let mut sc = scene();
    let id = sc.card(B, Battlefield, OWL);
    sc.cards(A, Hand, &["Test Echo", "Test Fall", "Test Coal"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Echo").pay().pass_all();
    s.pick("copy", |_, o| *o == OptionDesc::Card { card: id });
    let echo = s.find(A, Battlefield, "Test Echo").unwrap();
    s.cast("Test Fall").target_object(echo).pass_all();
    assert!(s.find(A, Graveyard, "Test Echo").is_some());
    assert!(s.st.stack.is_empty());
    s.cast("Test Coal").target_object(id).pass_all();
    assert!(s.find(B, Exile, OWL).is_some());
    assert!(s.st.stack.is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { .. })), 0);
}
#[test]
fn reject_unbound_shuffles_restricted_zones_and_unhandled_subabilities() {
    for bad in [
        ONE.replace("Shuffle$ True", "Shuffle$ False"),
        ONE.replace("TriggeredCardLKICopy", "TriggeredSourceLKICopy"),
        ONE.replace("Origin$ Any", "Origin$ Library"),
        ONE.replace(
            "Execute$ Return",
            "Execute$ Return | TriggerZones$ Battlefield",
        ),
        ALL.replace("TriggeredCardOwner", "TriggeredCardController"),
        ALL.replace("ChangeType$ Card", "ChangeType$ Creature"),
        ALL.replace("Shuffle$ True", "Shuffle$ True | SubAbility$ Effect"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn annihilator_and_the_graveyard_shuffle_resolve_separately() {
    use engine_core::{ChoiceKind, Response};
    let script = ALL.replace("PT:2/3", "PT:2/3\nK:Annihilator:2");
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[&script, DESTROY], &[]),
        588,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B] {
        sc.library(p, "Forest", 9);
    }
    let attacker = sc.card(A, Battlefield, LYNX);
    sc.card(A, Hand, "Test Fall");
    sc.card(A, Graveyard, "Forest");
    sc.cards(B, Battlefield, &["Island"; 3]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(attacker)).join(" ");
    assert!(
        text.contains("Annihilator 2") && text.contains("graveyard from anywhere"),
        "{text}"
    );
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker,
            defender: B,
        }
    });
    s.cast("Test Fall").target_object(attacker).pass_all();
    assert_eq!(s.st.stack.len(), 2);
    let n = s.events.len();
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut loaded] {
        g.pass_all();
        assert!(g.find(A, Library, LYNX).is_some());
        assert!(g.st.zones.graveyards[0].is_empty());
        assert_eq!(g.st.zones.libraries[0].len(), 12);
        assert_eq!(g.st.stack.len(), 1);
        g.pass_all();
        assert_eq!((g.who(), g.kind()), (B, ChoiceKind::Sacrifice));
        g.respond(Response::Pick(vec![0, 1])).keep_graveyard_order();
        assert_eq!(g.st.zones.graveyards[1].len(), 2);
        assert!(g.st.stack.is_empty());
    }
    assert_eq!(&s.events[n..], loaded.events);
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
}
