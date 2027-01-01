//! D-622. Two entry triggers, a single relationship, no targets.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, client::Seat,
    layers::chars, seat_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Tether Bird";
const BIRD:&str="Name:Test Tether Bird
ManaCost:0
Types:Creature Bird
PT:1/1
K:Soulbond
S:Mode$ Continuous | Affected$ Creature.PairedWith,Creature.Self+Paired | AddKeyword$ Flying | Description$ Text.
Oracle:Soulbond\\nAs long as this creature is paired with another creature, both creatures have flying.";
const FOX: &str =
    "Name:Test Tether Fox\nManaCost:0\nTypes:Creature Fox\nPT:2/3\nK:Shroud\nOracle:Shroud";
const CAT: &str = "Name:Test Tether Cat\nManaCost:0\nTypes:Creature Cat\nPT:2/2\nOracle:";
const REMOVE: &str = "Name:Test Tether Break\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Tether Theft\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const PHASE: &str = "Name:Test Tether Mist\nManaCost:0\nTypes:Instant\nA:SP$ Phases | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Tether Twins\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const MUTE: &str = "Name:Test Tether Hush\nManaCost:0\nTypes:Instant\nA:SP$ Animate | ValidTgts$ Permanent | RemoveAllAbilities$ True | SpellDescription$ Text.\nOracle:Text.";
const LARGE:&str="Name:Test Tether Giant
ManaCost:0
Types:Creature Giant
PT:3/3
K:Soulbond
S:Mode$ Continuous | Affected$ Creature.PairedWith,Creature.Self+Paired | AddPower$ 2 | AddToughness$ 2 | Description$ Text.
Oracle:Soulbond\\nAs long as this creature is paired with another creature, both creatures get +2/+2.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[BIRD, FOX, CAT, REMOVE, TAKE, PHASE, COPY, LARGE, MUTE],
            &[],
        ),
        622,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc
}
fn pair(s: &mut Script, source: ObjectId, partner: ObjectId) {
    assert_eq!(s.kind(), ChoiceKind::PairCreature { source });
    s.pick("partner", |_, o| *o == OptionDesc::Card { card: partner });
    assert_eq!(s.st.paired_with(source), Some(partner));
    assert_eq!(s.st.paired_with(partner), Some(source));
}
fn flight(s: &Script, card: ObjectId) -> bool {
    chars(&s.st, card).keywords.contains(&Keyword::Flying)
}
#[test]
fn self_entry_chooses_an_unpaired_partner_at_resolution_without_targeting() {
    let mut sc = scene();
    let fox = sc.card(A, Battlefield, "Test Tether Fox");
    let opponent = sc.card(B, Battlefield, "Test Tether Cat");
    sc.card(A, Hand, NAME);
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all();
    let bird = s.find(A, Battlefield, NAME).unwrap();
    let text = rules_text(s.st.card_def(bird)).join(" ");
    assert_eq!(text.matches("Soulbond").count(), 1, "{text}");
    assert!(
        text.to_lowercase().contains("both creatures have flying"),
        "{text}"
    );
    assert!(!flight(&s, bird));
    s.pass_all();
    assert_eq!(
        s.options(),
        [OptionDesc::Card { card: fox }, OptionDesc::Decline]
    );
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        pair(g, bird, fox);
        assert!(flight(g, bird) && flight(g, fox) && !flight(g, opponent));
        assert_eq!(g.count(|e| matches!(e, Event::Paired { .. })), 1);
        let v = seat_view(&g.st, Seat::Spectator);
        assert!(
            v.battlefield
                .iter()
                .any(|c| c.id == bird && c.paired_with == Some(fox))
        );
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn the_other_trigger_only_offers_the_entrant_and_can_be_declined() {
    let mut sc = scene();
    sc.cards(A, Hand, &[NAME, "Test Tether Fox", "Test Tether Cat"]);
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all();
    assert!(s.st.stack.is_empty());
    let bird = s.find(A, Battlefield, NAME).unwrap();
    s.cast("Test Tether Fox")
        .pass_all()
        .pass_all()
        .pick("decline", |_, o| *o == OptionDesc::Decline);
    s.cast("Test Tether Cat").pass_all().pass_all();
    let cat = s.find(A, Battlefield, "Test Tether Cat").unwrap();
    assert_eq!(
        s.options(),
        [OptionDesc::Card { card: cat }, OptionDesc::Decline]
    );
    pair(&mut s, bird, cat);
}
#[test]
fn a_new_object_cannot_replace_the_entrant_that_left() {
    let mut sc = scene();
    let bird = sc.card(A, Battlefield, NAME);
    sc.card(A, Battlefield, "Test Tether Fox");
    sc.cards(A, Hand, &["Test Tether Cat", "Test Tether Break"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Tether Cat").pass_all();
    let cat = s.find(A, Battlefield, "Test Tether Cat").unwrap();
    s.cast("Test Tether Break")
        .target_object(cat)
        .pass_all()
        .pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.paired_with(bird), None);
    s.cast("Test Tether Cat").pass_all().pass_all();
    let entrant = s.find(A, Battlefield, "Test Tether Cat").unwrap();
    assert_ne!(cat, entrant);
    pair(&mut s, bird, entrant);
}
#[test]
fn loss_of_either_member_ends_the_bonus_without_waiting_for_a_new_entry() {
    for action in ["Test Tether Break", "Test Tether Theft", "Test Tether Mist"] {
        for choose_source in [true, false] {
            let mut sc = scene();
            let bird = sc.card(A, Battlefield, NAME);
            sc.cards(A, Hand, &["Test Tether Cat", "Test Tether Fox"]);
            sc.card(B, Hand, action);
            let mut s = Script::new(sc.build());
            s.cast("Test Tether Cat").pass_all().pass_all();
            let cat = s.find(A, Battlefield, "Test Tether Cat").unwrap();
            pair(&mut s, bird, cat);
            s.cast("Test Tether Fox").pass_all();
            assert!(s.st.stack.is_empty());
            s.st = load_json(&save_json(&s.st)).unwrap();
            let (removed, stayed) = if choose_source {
                (bird, cat)
            } else {
                (cat, bird)
            };
            s.pass().cast(action).target_object(removed).pass_all();
            assert!(s.st.paired_with(stayed).is_none(), "{action}");
            assert!(!flight(&s, stayed));
            assert_eq!(s.count(|e| matches!(e, Event::Unpaired { .. })), 1);
        }
    }
}
#[test]
fn two_soulbond_abilities_can_make_only_one_pair_and_a_copy_gets_no_partner() {
    let mut sc = scene();
    let bird = sc.card(A, Battlefield, NAME);
    sc.cards(A, Hand, &["Test Tether Giant", "Test Tether Twins"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Tether Giant").pass_all();
    let giant = s.find(A, Battlefield, "Test Tether Giant").unwrap();
    s.respond(Response::Order(vec![0, 1])).pass_all();
    let ChoiceKind::PairCreature { source } = s.kind() else {
        panic!("expected a partner choice")
    };
    pair(&mut s, source, if source == bird { giant } else { bird });
    s.pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(chars(&s.st, giant).power, Some(5));
    assert_eq!(chars(&s.st, bird).power, Some(3));
    assert!(flight(&s, giant));
    s.cast("Test Tether Twins").target_object(giant).pass_all();
    let token = *s
        .st
        .zones
        .battlefield
        .iter()
        .find(|id| s.st.object(**id).is_token)
        .unwrap();
    assert_eq!(s.st.paired_with(token), None);
    assert_eq!(chars(&s.st, token).power, Some(3));
    assert!(!flight(&s, token));
    assert!(s.st.stack.is_empty());
}
#[test]
fn losing_soulbond_does_not_sever_the_pair() {
    let mut sc = scene();
    let bird = sc.card(A, Battlefield, NAME);
    sc.cards(A, Hand, &["Test Tether Cat", "Test Tether Hush"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Tether Cat").pass_all().pass_all();
    let cat = s.find(A, Battlefield, "Test Tether Cat").unwrap();
    pair(&mut s, bird, cat);
    assert!(flight(&s, cat));
    s.cast("Test Tether Hush").target_object(bird).pass_all();
    assert_eq!(s.st.paired_with(bird), Some(cat));
    assert!(!flight(&s, cat));
    assert_eq!(s.count(|e| matches!(e, Event::Unpaired { .. })), 0);
}
#[test]
fn unrelated_pair_filters_and_noncreature_sources_stay_blocked() {
    for bad in [
        BIRD.replace("K:Soulbond\n", ""),
        BIRD.replace("K:Soulbond", "K:Soulbond\nK:Soulbond"),
        BIRD.replace("Creature.Self+Paired", "Card.Self"),
        BIRD.replace("Creature Bird", "Artifact"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

const GUIDE: &str = "Name:Test Tidal Guide
ManaCost:0
Types:Creature Spirit
PT:2/2
K:Soulbond
S:Mode$ Continuous | Affected$ Creature.PairedWith,Card.Self+Paired | AddAbility$ Drift | AddSVar$ Back | Description$ Text.
SVar:Drift:AB$ ChangeZone | Cost$ U | Origin$ Battlefield | Destination$ Exile | Defined$ Self | RememberChanged$ True | ForgetOtherRemembered$ True | SubAbility$ Back | SpellDescription$ Text.
SVar:Back:DB$ ChangeZone | Defined$ Remembered | Origin$ All | GainControl$ True | Destination$ Battlefield
Oracle:Soulbond\\nAs long as this creature is paired with another creature, each of those creatures has \"{U}: Exile this creature, then return it to the battlefield under your control.\"";
fn guides() -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GUIDE, CAT, REMOVE, TAKE], &[]),
        623,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    let guide = sc.card(A, Battlefield, "Test Tidal Guide");
    sc.cards(A, Battlefield, &["Island", "Island"]);
    sc.cards(A, Hand, &["Test Tether Cat", "Test Tether Break"]);
    sc.card(B, Hand, "Test Tether Theft");
    let mut s = Script::new(sc.build());
    assert!(
        !s.options()
            .iter()
            .any(|o| matches!(o,OptionDesc::ActivateAbility{source,..}if *source==guide))
    );
    s.cast("Test Tether Cat").pass_all().pass_all();
    let cat = s.find(A, Battlefield, "Test Tether Cat").unwrap();
    pair(&mut s, guide, cat);
    (s, guide, cat)
}
#[test]
fn both_recipients_can_activate_and_the_returned_creature_can_pair_again() {
    for own in [true, false] {
        let (mut s, guide, cat) = guides();
        let (name, old, other) = if own {
            ("Test Tidal Guide", guide, cat)
        } else {
            ("Test Tether Cat", cat, guide)
        };
        s.activate(name).pay().pass_all();
        let new = s.find(A, Battlefield, name).unwrap();
        assert_ne!(old, new);
        assert_eq!(s.st.paired_with(other), None);
        assert_eq!(s.count(|e| matches!(e, Event::Unpaired { .. })), 1);
        s.pass_all();
        let (from, to) = if own { (new, cat) } else { (guide, new) };
        pair(&mut s, from, to);
    }
}
#[test]
fn the_ability_outlives_the_grant_and_keeps_its_controller() {
    let (mut s, guide, cat) = guides();
    s.activate("Test Tether Cat")
        .pay()
        .pass()
        .cast("Test Tether Theft")
        .target_object(cat)
        .pass_all();
    assert_eq!(chars(&s.st, cat).controller, B);
    assert_eq!(s.st.paired_with(guide), None);
    s.pass_all();
    let new = s.find(A, Battlefield, "Test Tether Cat").unwrap();
    assert_ne!(new, cat);
    assert_eq!(chars(&s.st, new).controller, A);
    s.pass_all();
    pair(&mut s, guide, new);
}
#[test]
fn a_source_that_left_before_resolution_cannot_be_fetched_from_hand() {
    let (mut s, guide, cat) = guides();
    s.activate("Test Tether Cat")
        .pay()
        .cast("Test Tether Break")
        .target_object(cat)
        .pass_all()
        .pass_all();
    assert!(s.st.stack.is_empty());
    assert!(s.find(A, Hand, "Test Tether Cat").is_some());
    assert!(s.find(A, Battlefield, "Test Tether Cat").is_none());
    assert_eq!(s.st.paired_with(guide), None);
}
#[test]
fn granting_a_return_does_not_enable_other_memory_chains() {
    for bad in [
        GUIDE.replace("Defined$ Self", "Defined$ Targeted"),
        GUIDE.replace("GainControl$ True", "GainControl$ False"),
        GUIDE.replace("Origin$ All", "Origin$ Graveyard"),
        GUIDE.replace(
            "ForgetOtherRemembered$ True",
            "ForgetOtherRemembered$ False",
        ),
        GUIDE.replace("Defined$ Remembered", "Defined$ ParentTarget"),
        GUIDE.replace(
            "Destination$ Battlefield",
            "Destination$ Battlefield | Tapped$ True",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
