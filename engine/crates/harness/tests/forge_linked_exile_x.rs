//! D-1235. Invented scripts. See docs/rules-notes/d1235-linked-exile-x.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response,
    stack::Target,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Exile, Graveyard, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Clock Tower";
const TOWER: &str = "Name:Test Clock Tower\nManaCost:0\nTypes:Artifact\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Hold | TriggerDescription$ Text.\n\
 SVar:Hold:DB$ ChangeZone | Origin$ Battlefield | Destination$ Exile | ValidTgts$ Permanent.nonLand+OppCtrl | TargetMin$ 0 | TargetMax$ Seats | TargetsForEachPlayer$ True | Duration$ UntilHostLeavesPlay\n\
 SVar:Seats:PlayerCountOpponents$Amount\n\
 A:AB$ ChangeZone | Cost$ X U | Origin$ Exile | Destination$ Graveyard | ValidTgts$ Card.ExiledWithSource+cmcEQX | SubAbility$ Restore | SpellDescription$ Text.\n\
 SVar:Restore:DB$ GainLife | Defined$ You | LifeAmount$ X\nSVar:X:Count$xPaid\nOracle:Text.";
const BELL: &str = "Name:Test High Bell\nManaCost:2\nTypes:Artifact\nOracle:";
const RING: &str = "Name:Test Low Bell\nManaCost:0\nTypes:Artifact\nOracle:";
const BREAK: &str = "Name:Test Break Clock\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const HIDE: &str = "Name:Test Hide Bell\nManaCost:0\nTypes:Instant\nA:SP$ Manifest | SpellDescription$ Text.\nOracle:Text.";
const FOG: &str = "Name:Test Frozen Mist\nManaCost:G\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";

fn setup(mana: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[TOWER, BELL, RING, BREAK, HIDE, FOG], &[]),
        1235,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Test Frozen Mist", 9);
    }
    sc.cards(A, Hand, &[NAME, "Test Break Clock"]);
    for _ in 0..mana {
        sc.card(A, Battlefield, "Island");
    }
    sc
}

fn enter(mana: usize) -> (Script, ObjectId, ObjectId, ObjectId) {
    let mut sc = setup(mana);
    let bell = sc.card(B, Battlefield, "Test High Bell");
    let ring = sc.card(C, Battlefield, "Test Low Bell");
    sc.card(B, Battlefield, "Forest");
    sc.card(A, Exile, "Test High Bell");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("for each opponent")
            && text.contains("up to one target nonland permanent")
            && text.contains("target card with mana value X exiled with")
            && text.contains("gain X life"),
        "{text}"
    );
    s.cast(NAME).pass_all();
    assert_eq!(
        s.options(),
        [OptionDesc::Target {
            target: Target::Object(bell)
        }]
    );
    s.target_object(bell).target_object(ring).pass_all();
    let host = s.find(A, Battlefield, NAME).unwrap();
    let two = s.find(B, Exile, "Test High Bell").unwrap();
    let zero = s.find(C, Exile, "Test Low Bell").unwrap();
    (s, host, two, zero)
}

#[test]
fn each_exact_price_selects_only_its_linked_card_and_cancels_only_that_return() {
    let (mut s, host, two, zero) = enter(3);
    s.activate(NAME);
    assert_eq!(s.kind(), ChoiceKind::ChooseX);
    assert_eq!(
        s.options(),
        [0, 2].map(|value| OptionDesc::AnnounceX { value })
    );
    let hash = s.st.state_hash();
    assert!(engine_core::step(&mut s.st, Response::Number(1)).is_err());
    assert_eq!(s.st.state_hash(), hash);
    let saved = save_json(&s.st);
    for (x, target, owner, name, other, back) in [
        (2, two, B, "Test High Bell", C, "Test Low Bell"),
        (0, zero, C, "Test Low Bell", B, "Test High Bell"),
    ] {
        let mut game = Script::new(load_json(&saved).unwrap());
        game.x(x);
        assert_eq!(
            game.options(),
            [OptionDesc::Target {
                target: Target::Object(target)
            }]
        );
        game.target_object(target).pay().pass_all();
        assert_eq!(game.st.player(A).life, 40 + x as i32);
        assert!(game.find(owner, Graveyard, name).is_some());
        game.cast("Test Break Clock").target_object(host).pass_all();
        assert!(game.find(other, Battlefield, back).is_some());
        assert!(game.find(owner, Battlefield, name).is_none());
        assert!(game.find(A, Exile, "Test High Bell").is_some());
    }
}

#[test]
fn source_departure_returns_the_cards_and_counteracts_the_only_target() {
    let (mut s, host, two, _) = enter(3);
    s.activate(NAME)
        .x(2)
        .target_object(two)
        .pay()
        .cast("Test Break Clock")
        .target_object(host)
        .pass_all();
    assert!(s.find(B, Battlefield, "Test High Bell").is_some());
    assert!(s.find(C, Battlefield, "Test Low Bell").is_some());
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    s.pass_all();
    copy.pass_all();
    assert_eq!(s.st.player(A).life, 40);
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
}

#[test]
fn no_affordable_link_means_no_activation_and_each_source_has_its_own_link() {
    let (mut s, _, _, _) = enter(2);
    s.activate(NAME);
    assert_eq!(s.options(), [OptionDesc::AnnounceX { value: 0 }]);
    for mana in [2, 3] {
        let mut sc = setup(mana);
        let blank = sc.card(A, Battlefield, NAME);
        let high = sc.card(B, Battlefield, "Test High Bell");
        let low = sc.card(C, Battlefield, "Test Low Bell");
        let mut s = Script::new(sc.build());
        s.cast(NAME)
            .pass_all()
            .target_object(high)
            .respond(Response::Pick(vec![]))
            .pass_all();
        assert!(!s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..}if *source==blank)));
        assert_eq!(
            s.has(|_, o| matches!(o, OptionDesc::ActivateAbility { .. })),
            mana == 3
        );
        assert_eq!(s.find(C, Battlefield, "Test Low Bell"), Some(low));
    }
}

#[test]
fn a_manifested_instant_is_a_card_in_exile_and_uses_its_face_up_mana_value() {
    let mut sc = setup(2);
    sc.card(B, Hand, "Test Hide Bell");
    let mut s = Script::new(sc.build());
    s.pass().cast("Test Hide Bell").pass_all();
    let hidden = *s
        .st
        .zones
        .battlefield
        .iter()
        .find(|id| s.st.object(**id).face_down.is_some())
        .unwrap();
    s.cast(NAME).pass_all().target_object(hidden).pass_all();
    let card = s.find(B, Exile, "Test Frozen Mist").unwrap();
    assert!(s.st.object(card).face_down.is_none());
    let host = s.find(A, Battlefield, NAME).unwrap();
    s.activate(NAME).x(1).target_object(card).pay();
    // The instant cannot return to the battlefield. The original
    // ability on the stack still refers to the same exiled object.
    s.cast("Test Break Clock").target_object(host).pass_all();
    assert_eq!(s.find(B, Exile, "Test Frozen Mist"), Some(card));
    s.pass_all();
    assert_eq!(s.st.player(A).life, 41);
    assert!(s.find(B, Graveyard, "Test Frozen Mist").is_some());
}

#[test]
fn mismatched_links_targets_and_payments_are_blocked() {
    for invalid in [
        TOWER.replace("Card.ExiledWithSource", "Permanent.ExiledWithSource"),
        TOWER.replace("+cmcEQX", "+cmcLEX"),
        TOWER.replace("X U", "U"),
        TOWER.replace("Duration$ UntilHostLeavesPlay", "Duration$ UntilEndOfTurn"),
        TOWER.replace("TargetMax$ Seats", "TargetMax$ 1"),
        TOWER.replace("LifeAmount$ X", "LifeAmount$ 1"),
        TOWER.replace("Destination$ Graveyard", "Destination$ Hand"),
    ] {
        assert!(!forge_test_blockers(&invalid).is_empty(), "{invalid}");
    }
}
