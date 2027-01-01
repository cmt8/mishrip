//! D-1743. The source is the new card. The event player caused the discard.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);

const HEX:&str="Name:Test Barbed Letter
ManaCost:2
Types:Artifact
T:Mode$ Discarded | ValidCard$ Card.Self | ValidCause$ SpellAbility.OppCtrl | Execute$ Hurt | TriggerDescription$ Text.
SVar:Hurt:DB$ LoseLife | Defined$ TriggeredCauseController | LifeAmount$ 2
Oracle:Text.";
const GUST: &str = "Name:Test Dry Gust
ManaCost:0
Types:Instant
A:SP$ Discard | Defined$ Player | Mode$ Random | NumCards$ 1 | SpellDescription$ Text.
Oracle:Toss a letter at random.";
const FOG:&str="Name:Test Blue Haze
ManaCost:2
Types:Enchantment
R:Event$ Moved | ValidCard$ Card.!token+OppOwn | Destination$ Graveyard | ActiveZones$ Battlefield | ReplaceWith$ Vanish | Description$ Text.
SVar:Vanish:DB$ ChangeZone | Origin$ All | Destination$ Exile | Defined$ ReplacedCard | Hidden$ True
Oracle:Text.";
const SHELF:&str="Name:Test High Shelf
ManaCost:2
Types:Artifact
R:Event$ Moved | ValidCard$ Card.YouCtrl | EffectOnly$ True | ActiveZones$ Battlefield | Discard$ True | ReplaceWith$ Keep | Optional$ True | Description$ Text.
SVar:Keep:DB$ ChangeZone | Defined$ ReplacedCard | Origin$ All | Destination$ Library | NoShuffle$ True | Hidden$ True
Oracle:Text.";
fn scene(hex: &str, gust: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[hex, gust, FOG, SHELF], &[]),
        13,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, "Test Dry Gust");
    sc
}

#[test]
fn only_the_opposing_cause_matches_and_the_owner_controls_the_ability() {
    for exile in [false, true] {
        let mut sc = scene(HEX, GUST);
        sc.card(A, Hand, "Test Barbed Letter");
        sc.card(B, Hand, "Test Barbed Letter");
        if exile {
            sc.card(A, Battlefield, "Test Blue Haze");
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Dry Gust").pass_all();
        assert_eq!(s.st.stack.len(), 1);
        let id = s
            .find(
                B,
                if exile { Exile } else { Graveyard },
                "Test Barbed Letter",
            )
            .unwrap();
        assert_eq!(s.st.stack[0].controller, B);
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            text.contains("an opponent controls causes you to discard")
                && text.contains("that player loses 2 life"),
            "{text}"
        );
        s.pass_all();
        assert_eq!(s.st.player(A).life, 38);
        assert_eq!(s.st.player(B).life, 40);
        assert_eq!(s.st.player(C).life, 40);
    }
}

#[test]
fn choosing_which_card_to_discard_still_counts_and_the_new_target_is_independent() {
    let card = HEX.replace(
        "LoseLife | Defined$ TriggeredCauseController | LifeAmount$ 2",
        "CopyPermanent | ValidTgts$ Permanent",
    );
    let mut sc = scene(
        &card,
        &GUST
            .replace("Random", "TgtChoose")
            .replace(" at random", ""),
    );
    let forest = sc.card(C, Battlefield, "Forest");
    sc.card(B, Hand, "Test Barbed Letter");
    sc.card(B, Hand, "Island");
    let mut s = Script::new(sc.build());
    s.cast("Test Dry Gust").pass_all();
    assert_eq!(s.who(), B);
    assert_eq!(s.kind(), ChoiceKind::Discard);
    s.respond(Response::Pick(vec![0]));
    assert_eq!(s.who(), B);
    s.target_object(forest).pass_all();
    let copy = s.find(B, Battlefield, "Forest").unwrap();
    assert!(s.st.object(copy).is_token);
}

#[test]
fn hidden_library_destination_does_not_announce_the_card() {
    for accept in [true, false] {
        let mut sc = scene(HEX, GUST);
        sc.card(B, Battlefield, "Test High Shelf");
        sc.card(B, Hand, "Test Barbed Letter");
        let mut s = Script::new(sc.build());
        s.cast("Test Dry Gust").pass_all();
        assert_eq!(s.kind(), ChoiceKind::DiscardOnTop);
        let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
        s.pick("choose destination", |_, o| {
            if accept {
                matches!(o, OptionDesc::Card { .. })
            } else {
                matches!(o, OptionDesc::Decline)
            }
        });
        assert_eq!(s.st.stack.len(), usize::from(!accept));
        if accept {
            assert!(s.find(B, Library, "Test Barbed Letter").is_some());
        } else {
            s.pass_all();
            assert_eq!(s.st.player(A).life, 38);
        }
    }
}

#[test]
fn invalid_discard_trigger_shapes_stay_blocked() {
    for bad in [
        HEX.replace("SpellAbility.OppCtrl", "SpellAbility"),
        HEX.replace("Card.Self", "Card.YouCtrl"),
        HEX.replace("ValidCause$", "TriggerZones$ Battlefield | ValidCause$"),
        HEX.replace("TriggeredCauseController", "TriggeredPlayer"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn an_opponents_unless_cost_is_still_an_opposing_instruction() {
    let tax="Name:Test Paper Toll
ManaCost:0
Types:Instant
A:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | UnlessCost$ Discard<0/Hand> | SpellDescription$ Text.
Oracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[HEX, GUST, tax], &[]),
        13,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Hand, &["Test Dry Gust", "Test Barbed Letter"]);
    sc.card(B, Hand, "Test Paper Toll");
    let mut s = Script::new(sc.build());
    s.cast("Test Dry Gust");
    let original = s.st.stack[0].id;
    s.pass()
        .cast("Test Paper Toll")
        .target_object(original)
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
    s.pick("pay", |_, o| matches!(o, OptionDesc::PayCost { .. }));
    assert_eq!(s.st.stack.len(), 2);
    assert_eq!(s.st.stack[1].controller, A);
    s.pass_all();
    assert_eq!(s.st.player(B).life, 38);
    assert_eq!(s.st.stack[0].id, original);
}
#[test]
fn check_the_discarded_cards_intervening_condition_twice() {
    let watched = HEX.replace("Execute$ Hurt", "IsPresent$ Land.YouCtrl | Execute$ Hurt");
    let lift="Name:Test Lift
ManaCost:0
Types:Instant
A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Land | SpellDescription$ Text.
Oracle:Text.";
    for has_land in [false, true] {
        let mut sc = Scenario::new(
            GameConfig::commander(3),
            forge_test_catalog(
                &[
                    &watched,
                    &GUST.replace("Defined$ Player", "ValidTgts$ Player"),
                    lift,
                ],
                &[],
            ),
            13,
        );
        sc.turn(A, Step::PrecombatMain);
        sc.card(A, Hand, "Test Dry Gust");
        sc.card(B, Hand, "Test Barbed Letter");
        let land = has_land.then(|| sc.card(B, Battlefield, "Plains"));
        sc.card(C, Hand, "Test Lift");
        sc.card(C, Hand, "Forest");
        let mut s = Script::new(sc.build());
        s.cast("Test Dry Gust").target_player(B).pass_all();
        assert_eq!(s.st.stack.len(), usize::from(has_land));
        if let Some(land) = land {
            s.pass()
                .pass()
                .cast("Test Lift")
                .target_object(land)
                .pass_all()
                .pass_all();
            assert!(s.st.stack.is_empty());
            assert_eq!(s.st.player(A).life, 40);
        }
    }
}
