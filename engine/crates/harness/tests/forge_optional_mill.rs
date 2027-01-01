//! D-286. A choice to mill the specified number of cards.
//! See docs/rules-notes/d286-optional-mill.md. Invented scripts only.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const OFFER: &str = "Name:Test Silt\nManaCost:0\nTypes:Instant\n\
    A:SP$ Mill | Defined$ You | NumCards$ 2 | Optional$ True | SubAbility$ More | SpellDescription$ Text.\n\
    SVar:More:DB$ GainLife | LifeAmount$ 3\nOracle:You may mill two cards. You gain 3 life.";
const NOTE: &str = "Name:Test Silt\nManaCost:0\nTypes:Instant\n\
    A:SP$ Mill | Defined$ You | NumCards$ 2 | Optional$ True | RememberMilled$ True | SubAbility$ More | SpellDescription$ Text.\n\
    SVar:More:DB$ GainLife | LifeAmount$ X | SubAbility$ Clean\n\
    SVar:Clean:DB$ Cleanup | ClearRemembered$ True\nSVar:X:Remembered$Valid Land\nOracle:You may mill two cards. You gain 1 life for each land card milled this way.";

fn setup(card: &str, n: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[card], &[]),
        286,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(A, "Forest", n);
    sc.library(B, "Forest", 6);
    sc.card(A, Zone::Hand, "Test Silt");
    sc
}
fn answer(s: &mut Script, accept: bool) {
    assert_eq!(s.kind(), ChoiceKind::MayAbility);
    let option = if accept {
        OptionDesc::Accept
    } else {
        OptionDesc::Decline
    };
    s.pick("mill", |_, o| *o == option).keep_graveyard_order();
}

#[test]
fn offer_a_single_yes_or_no_and_always_perform_the_follow_up() {
    for accept in [true, false] {
        let mut s = Script::new(setup(OFFER, 2).build());
        let id = s.find(A, Zone::Hand, "Test Silt").unwrap();
        assert!(rules_text(s.st.card_def(id))[0].starts_with("You may mill two cards"));
        s.cast("Test Silt").pass_all();
        assert_eq!(s.st.player(A).life, 20);
        assert_eq!(s.st.zones.libraries[0].len(), 2);
        assert_eq!(s.options().len(), 2);
        s.st = load_json(&save_json(&s.st)).unwrap();
        answer(&mut s, accept);
        assert_eq!(s.st.zones.libraries[0].len(), if accept { 0 } else { 2 });
        assert_eq!(s.st.player(A).life, 23);
        assert_eq!(s.st.zones.libraries[1].len(), 6);
    }
}

#[test]
fn cannot_choose_a_partial_mill_but_mandatory_mill_takes_what_is_available() {
    let forced = OFFER
        .replace(" | Optional$ True", "")
        .replace("You may mill", "Mill");
    for n in 0..2 {
        for (card, left) in [(OFFER, n), (forced.as_str(), 0)] {
            let mut s = Script::new(setup(card, n).build());
            s.cast("Test Silt").pass_all();
            assert_eq!(s.kind(), ChoiceKind::Priority);
            assert!(s.st.stack.is_empty());
            assert_eq!(s.st.zones.libraries[0].len(), left);
            assert_eq!(s.st.player(A).life, 23);
        }
    }
}

#[test]
fn remember_only_cards_that_were_milled_this_way() {
    for n in [1, 3] {
        for accept in [false, true] {
            let mut sc = setup(NOTE, n);
            sc.card(A, Zone::Graveyard, "Forest");
            let mut s = Script::new(sc.build());
            s.cast("Test Silt").pass_all();
            if n >= 2 {
                answer(&mut s, accept);
            }
            assert_eq!(s.kind(), ChoiceKind::Priority);
            assert_eq!(s.st.player(A).life, if accept && n >= 2 { 22 } else { 20 });
        }
    }
}

#[test]
fn an_optional_mill_on_entry_still_uses_the_stack() {
    let source = "Name:Test Silt\nManaCost:0\nTypes:Artifact\n\
        T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Ask | TriggerDescription$ Text.\n\
        SVar:Ask:DB$ Mill | NumCards$ 2 | Optional$ True\nOracle:When this artifact enters, you may mill two cards.";
    let mut s = Script::new(setup(source, 4).build());
    s.cast("Test Silt").pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    answer(&mut s, true);
    assert_eq!(s.st.zones.libraries[0].len(), 2);
}

#[test]
fn reject_an_unclear_choice_or_different_player() {
    for bad in [
        OFFER.replace("True", "False"),
        OFFER.replace("True", "Sometimes"),
        OFFER.replace("Defined$ You", "Defined$ Opponent"),
        OFFER.replace("Defined$ You", "ValidTgts$ Player"),
        OFFER.replace(
            "Optional$ True",
            "Optional$ True | OptionalDecider$ Opponent",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn a_reflexive_follow_up_requires_an_actual_mill() {
    let reflexive=OFFER.replace("SVar:More:DB$ GainLife", "SVar:More:DB$ ImmediateTrigger | Execute$ Gift | TriggerDescription$ Text.\nSVar:Gift:DB$ GainLife")
        .replace("You gain 3 life.","When you do, you gain 3 life.");
    for (size, accept) in [(1, false), (3, false), (3, true)] {
        let mut s = Script::new(setup(&reflexive, size).build());
        s.cast("Test Silt").pass_all();
        if size >= 2 {
            answer(&mut s, accept);
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.stack.len(), usize::from(accept));
        if accept {
            s.pass_all();
        }
        assert_eq!(s.st.player(A).life, if accept { 23 } else { 20 });
    }
}
