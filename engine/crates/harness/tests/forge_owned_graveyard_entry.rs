//! D-2254. See docs/rules-notes/d2254-owned-graveyard-entry.md.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, layers::chars, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Dusk Machine";
const MACHINE: &str = "Name:Test Dusk Machine\nManaCost:0\nTypes:Artifact Creature Bird\nPT:1/2\n\
T:Mode$ ChangesZone | Origin$ Graveyard | Destination$ Battlefield | TriggerZones$ Battlefield | ValidCard$ Card.Self+YouOwn | Execute$ Exchange | TriggerDescription$ When CARDNAME enters from your graveyard, test.\n\
SVar:Exchange:AB$ Draw | Cost$ Discard<1/Hand> | Defined$ You | NumCards$ 3\n\
K:Unearth:1\nOracle:When this creature enters from your graveyard, test.\\nUnearth {1}";
const RAISE: &str = "Name:Test Dusk Rise\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Graveyard | Destination$ Battlefield | GainControl$ True | SpellDescription$ Text.\nOracle:Put target creature card from a graveyard onto the battlefield under your control.";
const KILL: &str = "Name:Test Dusk Ash\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[MACHINE, RAISE, KILL], &[]),
        2254,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Battlefield, "Forest");
    sc
}
fn answer(s: &mut Script, pay: bool) {
    assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
    s.pick("hand payment", |_, o| {
        if pay {
            matches!(o,OptionDesc::PayCost{cost} if cost.discard_hand)
        } else {
            *o == OptionDesc::Decline
        }
    });
}

#[test]
fn cr_702_84_unearth_offers_an_empty_hand_payment_and_reloads_before_drawing() {
    for pay in [false, true] {
        let mut sc = scene();
        let card = sc.card(A, Graveyard, NAME);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(card)).join(" ");
        assert!(
            text.contains("from your graveyard")
                && text.contains("you may discard your hand. If you do, draw three cards"),
            "{text}"
        );
        s.activate(NAME).pay().pass_all();
        let permanent = s.find(A, Battlefield, NAME).unwrap();
        assert!(chars(&s.st, permanent).has(Keyword::Haste));
        s.pass_all();
        let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut loaded] {
            answer(g, pay);
            assert_eq!(g.st.zones.hands[A.index()].len(), if pay { 3 } else { 0 });
        }
        assert_eq!(s.st.state_hash(), loaded.st.state_hash());
    }
}

#[test]
fn cr_603_6a_only_the_arriving_card_from_the_controllers_graveyard_triggers() {
    for owner in [A, B] {
        let mut sc = scene();
        sc.card(A, Battlefield, NAME);
        sc.cards(A, Hand, &["Test Dusk Rise", "Test Dusk Ash", "Forest"]);
        let id = sc.card(owner, Graveyard, NAME);
        let mut s = Script::new(sc.build());
        s.cast("Test Dusk Rise").target_object(id).pay().pass_all();
        assert_eq!(s.st.stack.len(), usize::from(owner == A));
        let entering = *s.st.zones.battlefield.last().unwrap();
        assert_eq!(chars(&s.st, entering).controller, A);
        assert_eq!(s.st.object(entering).owner, owner);
        if owner == A {
            s.cast("Test Dusk Ash")
                .target_object(entering)
                .pay()
                .pass_all()
                .pass_all();
            answer(&mut s, true);
            assert_eq!(s.st.zones.hands[A.index()].len(), 3);
            assert!(s.find(A, Graveyard, "Forest").is_some());
        }
    }
}

#[test]
fn cr_400_7_entry_from_the_stack_does_not_trigger() {
    let mut sc = scene();
    sc.card(A, Hand, NAME);
    let mut s = Script::new(sc.build());
    s.cast(NAME).pay().pass_all();
    assert!(s.st.stack.is_empty());
    assert!(s.find(A, Battlefield, NAME).is_some());
}

#[test]
fn reject_unrelated_ownership_and_zones() {
    for (a, b) in [
        ("Card.Self+YouOwn", "Card.Self+OppOwn"),
        ("Origin$ Graveyard", "Origin$ Library"),
        ("TriggerZones$ Battlefield", "TriggerZones$ Graveyard"),
        ("enters from your graveyard", "enters from exile"),
    ] {
        let bad = MACHINE.replace(a, b);
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
