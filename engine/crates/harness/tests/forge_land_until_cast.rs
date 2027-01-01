//! D-1548. See docs/rules-notes/d1548-hand-exile-until-cast.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId,
    actions::move_object,
    layers::abilities,
    mana::ManaType,
    testing::Scenario,
    turn::Step,
    zones::{LibraryPosition, Zone::*},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Beacon Fox";
const FOX: &str = "Name:Test Beacon Fox\nManaCost:2\nTypes:Creature Fox\nPT:2/2\nK:Flash\n\
A:AB$ Effect | Cost$ 1 ExileFromHand<1/CARDNAME> | ActivationZone$ Hand | ValidTgts$ Land | RememberObjects$ Targeted & Self | StaticAbilities$ Land,May | Triggers$ Cast | ImprintCards$ Self | Duration$ Permanent | ForgetOnMoved$ Exile | SpellDescription$ Text.\n\
SVar:Land:Mode$ Continuous | AffectedZone$ Battlefield | Affected$ Card.IsRemembered+!IsImprinted | AddAbility$ Pair\n\
SVar:Pair:AB$ Mana | Cost$ T | Produced$ C | Amount$ 2\n\
SVar:May:Mode$ Continuous | MayPlay$ True | Affected$ Card.IsImprinted+IsRemembered | AffectedZone$ Exile | Secondary$ True\n\
SVar:Cast:Mode$ SpellCast | ValidCard$ Card.IsImprinted+IsRemembered+wasCastFromExile | Execute$ Out | Static$ True\n\
SVar:Out:DB$ ChangeZone | Origin$ Command | Destination$ Exile | Defined$ Self\nOracle:Text.";
const STOP: &str = "Name:Test Beacon Stop\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const LENS: &str = "Name:Test Beacon Lens\nManaCost:1\nTypes:Artifact\n\
A:AB$ CopySpellAbility | Cost$ T | TargetType$ Activated.YouCtrl,Triggered.YouCtrl | ValidTgts$ Card.Colorless,Emblem | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target ability you control from a colorless source. You may choose new targets for the copy.";
fn setup(who: PlayerId) -> (Script, ObjectId) {
    board(who, false)
}
// D-2039. The payment card can leave exile before or after resolution.
const PULL: &str = "Name:Test Beacon Pull\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Card.faceUp | Origin$ Exile | ChangeNum$ 1 | Destination$ Graveyard | SpellDescription$ Text.\nOracle:Text.";
const AGAIN: &str = "Name:Test Beacon Again\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Card | Origin$ Graveyard | Destination$ Exile | SpellDescription$ Text.\nOracle:Text.";
fn board(who: PlayerId, extras: bool) -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[FOX, STOP, LENS, PULL, AGAIN], &[]),
        1548,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Hand, NAME);
    sc.card(B, Hand, "Test Beacon Stop");
    sc.card(A, Battlefield, "Island");
    if extras {
        sc.cards(A, Battlefield, &["Test Beacon Lens", "Plains", "Mountain"]);
        sc.cards(B, Hand, &["Test Beacon Pull", "Test Beacon Again"]);
    }
    let land = sc.card(who, Battlefield, "Forest");
    (Script::new(sc.build()), land)
}
fn activate(s: &mut Script, land: ObjectId) -> ObjectId {
    s.activate(NAME)
        .target_object(land)
        .tap("Island", ManaType::Blue)
        .pay();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.stack.len(), 1);
    let card = s.find(A, Exile, NAME).unwrap();
    assert_eq!(s.st.stack[0].remembered, [card]);
    card
}
fn grant(s: &Script, land: ObjectId) -> bool {
    abilities(&s.st, land)
        .iter()
        .any(|(_, def)| **def == card_model::land_mana_pair())
}
fn may_cast(s: &Script, card: ObjectId) -> bool {
    s.has(|_, o| *o == OptionDesc::CastSpell { card })
}

#[test]
fn exiled_cost_grants_the_two_mana_needed_to_cast_it_and_ends_after_payment() {
    let (mut s, land) = setup(A);
    let id = s.find(A, Hand, NAME).unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("from your hand")
            && !text.contains("graveyard")
            && text.contains("{C}{C}")
            && text.contains("until this card is cast"),
        "{text}"
    );
    let card = activate(&mut s, land);
    assert!(!grant(&s, land));
    s.pass_all();
    assert!(grant(&s, land));
    assert!(may_cast(&s, card));
    let n = s.events.len();
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut loaded] {
        g.cast(NAME);
        assert!(grant(g, land));
        g.tap("Forest", ManaType::Colorless).pay();
        assert!(g.st.object(land).tapped);
        assert!(!grant(g, land));
        let spell = g.st.stack[0].id;
        g.pass()
            .cast("Test Beacon Stop")
            .target_object(spell)
            .pass_all();
        assert!(g.find(A, Graveyard, NAME).is_some());
        assert!(!grant(g, land));
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
    assert_eq!(&s.events[n..], loaded.events);
}

#[test]
fn moving_the_paid_card_without_casting_it_never_ends_the_land_grant() {
    for before in [false, true] {
        let (mut s, land) = board(A, true);
        let card = activate(&mut s, land);
        if !before {
            s.pass_all();
        }
        if !before {
            assert!(may_cast(&s, card));
        }
        s.pass()
            .cast("Test Beacon Pull")
            .target_object(card)
            .pass_all();
        let old = s.find(A, Graveyard, NAME).unwrap();
        s.pass()
            .cast("Test Beacon Again")
            .target_object(old)
            .pass_all();
        let new = s.find(A, Exile, NAME).unwrap();
        if before {
            s.pass_all();
        }
        assert!(grant(&s, land));
        assert!(!may_cast(&s, new));
        assert_ne!(card, new);
    }
}

#[test]
fn a_lost_target_leaves_the_cost_paid_without_a_casting_permission() {
    let (mut s, land) = board(A, true);
    let card = activate(&mut s, land);
    let old = move_object(&mut s.st, land, Graveyard, LibraryPosition::Top, None);
    let new = move_object(&mut s.st, old, Battlefield, LibraryPosition::Top, Some(A));
    s.pass_all();
    assert_eq!(s.find(A, Exile, NAME), Some(card));
    assert!(!grant(&s, new));
    assert!(!may_cast(&s, card));
}
#[test]
fn the_land_controller_gets_the_mana_ability_but_no_cast_permission() {
    let (mut s, land) = setup(B);
    let card = activate(&mut s, land);
    s.pass_all();
    assert!(grant(&s, land));
    assert!(!s.has(|_, o| matches!(o,OptionDesc::TapForMana{source,..} if *source==land)));
    s.pass();
    assert!(!may_cast(&s, card));
    s.tap("Forest", ManaType::Colorless);
    assert!(s.st.object(land).tapped);
}
#[test]
fn reject_different_costs_grants_and_end_conditions() {
    for (a, b) in [
        ("1/CARDNAME", "1/Card"),
        ("ActivationZone$ Hand", "ActivationZone$ Graveyard"),
        ("ValidTgts$ Land", "ValidTgts$ Permanent"),
        ("Amount$ 2", "Amount$ 3"),
        ("Produced$ C", "Produced$ G"),
        ("Static$ True", "Static$ False"),
        ("+wasCastFromExile", ""),
        ("Duration$ Permanent", "Duration$ UntilEndOfTurn"),
        ("AffectedZone$ Exile", "AffectedZone$ Hand"),
        ("Origin$ Command", "Origin$ Battlefield"),
    ] {
        let bad = FOX.replace(a, b);
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn copying_the_activation_tracks_the_same_cost_for_both_lands() {
    let (mut s, land) = board(A, true);
    let plains = s.find(A, Battlefield, "Plains").unwrap();
    let card = activate(&mut s, land);
    let activation = s.st.stack[0].id;
    s.activate("Test Beacon Lens")
        .target_object(activation)
        .pass_all();
    s.target_object(plains);
    assert_eq!(s.st.stack[1].remembered, [card]);
    s.pass_all().pass_all();
    assert!(grant(&s, land) && grant(&s, plains));
    assert!(may_cast(&s, card));
    s.cast(NAME).tap("Plains", ManaType::Colorless).pay();
    assert!(!grant(&s, land) && !grant(&s, plains));
    s.pass_all();
    assert!(s.find(A, Battlefield, NAME).is_some());
}
