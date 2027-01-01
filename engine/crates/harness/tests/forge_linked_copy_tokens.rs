//! D-1442. See docs/rules-notes/d1442-linked-copy-tokens.md.
use card_model::{CardType, describe::rules_text};
use engine_core::{
    Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const MAKER:&str="Name:Test Cloud Smith
ManaCost:4
Types:Creature Elf
PT:2/4
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature.!token+OppCtrl | Execute$ Store | TriggerZones$ Battlefield | TriggerDescription$ Text.
SVar:Store:DB$ Pump | ImprintCards$ Remembered | SubAbility$ Form
SVar:Form:DB$ CopyPermanent | Defined$ TriggeredCardLKICopy | AddTypes$ Artifact | Controller$ You | RememberTokens$ True | SubAbility$ Retire
SVar:Retire:DB$ ChangeZoneAll | Origin$ Battlefield | Destination$ Exile | ChangeType$ Card.IsImprinted
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Any | ValidCard$ Card.Self | TriggerZones$ Battlefield | Static$ True | Execute$ Tidy
SVar:Tidy:DB$ Cleanup | ClearImprinted$ True | ClearRemembered$ True
Oracle:Text.";
const DOUBLE: &str = "Name:Test Split Cloud\nManaCost:3\nTypes:Enchantment\nR:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | ReplaceWith$ Twice | Description$ Text.\nSVar:Twice:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
const BIRD: &str =
    "Name:Test Cloud Hawk\nManaCost:0\nTypes:Creature Bird\nPT:3/1\nK:Flying\nOracle:Flying";
const FOX: &str = "Name:Test Cloud Fox\nManaCost:0\nTypes:Creature Fox\nPT:2/2\nOracle:";
const MOMENT: &str = "Name:Test Fleeting Cloud\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const MIRROR: &str = "Name:Test Mirror Cloud\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const GRAB: &str = "Name:Test Cloud Hook\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const REPEAT: &str = "Name:Test Cloud Lens\nManaCost:2\nTypes:Artifact\nA:AB$ CopySpellAbility | Cost$ T | TargetType$ Triggered | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Copy target triggered ability.";
const CLONE: &str = "Name:Test Cloud Mask\nManaCost:1\nTypes:Creature Shapeshifter\nPT:1/2\nA:AB$ Clone | Cost$ 0 | ValidTgts$ Creature | GainThisAbility$ True | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                MAKER, DOUBLE, BIRD, FOX, MOMENT, MIRROR, GRAB, REPEAT, CLONE,
            ],
            &[],
        ),
        1442,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.cards(A, Hand, &["Test Cloud Hawk", "Test Cloud Fox"]);
    sc
}
fn tokens(s: &Script) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.st.object(id).is_token)
        .collect()
}
fn exiled(s: &Script, id: ObjectId) -> bool {
    s.count(|e| matches!(e,Event::ZoneChange{old,to:Exile,..} if *old==id)) == 1
}
#[test]
fn each_resolution_replaces_the_whole_earlier_group_but_no_other_copies() {
    let mut sc = scene();
    let maker = sc.card(B, Battlefield, "Test Cloud Smith");
    sc.card(B, Battlefield, "Test Split Cloud");
    sc.cards(
        A,
        Hand,
        &[
            "Test Cloud Hook",
            "Test Mirror Cloud",
            "Test Fleeting Cloud",
        ],
    );
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(maker)).join(" ");
    assert!(
        text.contains("artifact") && text.contains("all other tokens"),
        "{text}"
    );
    s.cast("Test Cloud Hawk").pass_all();
    let bird = s.find(A, Battlefield, "Test Cloud Hawk").unwrap();
    s.cast("Test Fleeting Cloud")
        .target_object(bird)
        .pass_all()
        .pass_all();
    let old = tokens(&s);
    assert_eq!(old.len(), 2);
    for &id in &old {
        let c = chars(&s.st, id);
        assert!(c.is(CardType::Artifact) && c.is(CardType::Creature) && c.has_subtype("Bird"));
        assert_eq!(c.controller, B);
    }
    s.cast("Test Cloud Hook").target_object(old[0]).pass_all();
    s.cast("Test Mirror Cloud").target_object(old[1]).pass_all();
    assert!(
        s.st.stack.is_empty(),
        "a token must not trigger the ability"
    );
    let unrelated = *tokens(&s).last().unwrap();
    assert!(!old.contains(&unrelated));
    assert!(chars(&s.st, unrelated).is(CardType::Artifact));
    s.cast("Test Cloud Fox").pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        assert!(old.iter().all(|&id| g.st.still_there(id)));
        g.pass_all();
        assert!(old.iter().all(|&id| exiled(g, id)));
        assert!(g.st.still_there(unrelated));
        let current = tokens(g);
        assert_eq!(current.len(), 3);
        assert_eq!(
            current
                .iter()
                .filter(|&&id| chars(&g.st, id).has_subtype("Fox"))
                .count(),
            2
        );
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn separate_sources_and_departure_only_leave_their_own_tokens() {
    let mut sc = scene();
    let first = sc.card(B, Battlefield, "Test Cloud Smith");
    sc.card(B, Battlefield, "Test Cloud Smith");
    sc.card(A, Hand, "Test Fleeting Cloud");
    let mut s = Script::new(sc.build());
    s.cast("Test Cloud Hawk")
        .pass_all()
        .respond(Response::Order(vec![0, 1]))
        .pass_all()
        .pass_all();
    let old = tokens(&s);
    assert_eq!(old.len(), 2);
    s.cast("Test Fleeting Cloud")
        .target_object(first)
        .pass_all();
    assert_eq!(tokens(&s), old);
    s.cast("Test Cloud Fox").pass_all().pass_all();
    assert_eq!(tokens(&s).len(), 2);
    assert_eq!(old.iter().filter(|&&id| exiled(&s, id)).count(), 1);
}
#[test]
fn pending_trigger_retains_the_link_once_the_source_has_left() {
    let mut sc = scene();
    let source = sc.card(B, Battlefield, "Test Cloud Smith");
    sc.card(A, Hand, "Test Fleeting Cloud");
    let mut s = Script::new(sc.build());
    s.cast("Test Cloud Hawk").pass_all().pass_all();
    let old = tokens(&s)[0];
    s.cast("Test Cloud Fox")
        .pass_all()
        .cast("Test Fleeting Cloud")
        .target_object(source)
        .pass_all();
    assert!(s.st.still_there(old));
    s.pass_all();
    assert!(exiled(&s, old));
    assert_eq!(tokens(&s).len(), 1);
}
#[test]
fn a_trigger_copy_uses_the_same_link_despite_other_control() {
    let mut sc = scene();
    sc.card(B, Battlefield, "Test Cloud Smith");
    sc.card(A, Battlefield, "Test Cloud Lens");
    let mut s = Script::new(sc.build());
    s.cast("Test Cloud Hawk").pass_all();
    let trigger = s.st.stack[0].id;
    s.activate("Test Cloud Lens")
        .target_object(trigger)
        .pay()
        .pass_all()
        .pass_all();
    let created = tokens(&s)[0];
    assert_eq!(chars(&s.st, created).controller, A);
    s.pass_all();
    assert!(exiled(&s, created));
    assert_eq!(tokens(&s).len(), 1);
    assert_eq!(chars(&s.st, tokens(&s)[0]).controller, B);
}
#[test]
fn reacquiring_a_linked_trigger_gives_a_distinct_link() {
    let mut sc = scene();
    let maker = sc.card(A, Battlefield, "Test Cloud Smith");
    let clone = sc.card(B, Battlefield, "Test Cloud Mask");
    let mut s = Script::new(sc.build());
    for card in ["Test Cloud Hawk", "Test Cloud Fox"] {
        s.pass()
            .pick(
                "become a copy",
                |_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==clone),
            )
            .target_object(maker)
            .pay()
            .pass_all();
        s.cast(card).pass_all();
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
    }
    assert_eq!(tokens(&s).len(), 2);
}
#[test]
fn mismatched_imprint_token_or_cleanup_sequences_stay_blocked() {
    for (from, to) in [
        ("Card.IsImprinted", "Card.IsRemembered"),
        ("Static$ True", "Static$ False"),
        ("RememberTokens$ True", "RememberTokens$ False"),
        ("ClearImprinted$ True", "ClearImprinted$ False"),
        ("Controller$ You", "Controller$ Opponent"),
        ("ImprintCards$ Remembered", "ImprintCards$ Self"),
        (
            "AddTypes$ Artifact",
            "AddTypes$ Artifact | NonLegendary$ True",
        ),
    ] {
        assert!(
            !forge_test_blockers(&MAKER.replace(from, to)).is_empty(),
            "{to}"
        );
    }
}
