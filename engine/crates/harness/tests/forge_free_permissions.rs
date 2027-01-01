//! D-328. See docs/rules-notes/d328-free-permissions.md.
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Exile, Graveyard, Hand, Library};
use engine_core::{ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, player_view};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GATE: &str = "Name:Test Blue Gate\nManaCost:3\nTypes:Enchantment\n\
    S:Mode$ Continuous | Affected$ Card.nonLand+YouOwn | MayPlay$ True | MayPlayWithoutManaCost$ True | AffectedZone$ Hand | Description$ Text.\nOracle:You may cast spells from your hand without paying their mana costs.";
const AEGIS: &str = "Name:Test Bronze Aegis\nManaCost:9 U\nTypes:Instant\n\
    A:SP$ GainLife | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:You gain 4 life.";
const SCOUT: &str = "Name:Test Bronze Scout\nManaCost:0\nTypes:Artifact\n\
    A:AB$ Dig | Cost$ T | Defined$ You | DigNum$ 1 | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ Later | SpellDescription$ Text.\n\
    SVar:Later:DB$ Effect | RememberObjects$ RememberedCard | StaticAbilities$ DoPlay | SubAbility$ Cleanup | ExileOnMoved$ Exile\n\
    SVar:DoPlay:Mode$ Continuous | MayPlay$ True | MayPlayWithoutManaCost$ True | Affected$ Card.IsRemembered | AffectedZone$ Exile | Description$ Text.\n\
    SVar:Cleanup:DB$ Cleanup | ClearRemembered$ True\nOracle:Exile the top card of your library. Until end of turn, you may play that card without paying its mana cost.";
fn setup(extra: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(extra, &[]),
        328,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}

#[test]
fn cr_118_9_free_option_for_the_controllers_hand_only() {
    let mut sc = setup(&[GATE, AEGIS]);
    sc.card(A, Battlefield, "Test Blue Gate");
    let hand = sc.card(A, Hand, "Test Bronze Aegis");
    sc.card(A, Graveyard, "Test Bronze Aegis");
    sc.card(A, Exile, "Test Bronze Aegis");
    sc.card(B, Hand, "Test Bronze Aegis");
    let mut s = Script::new(sc.build());
    assert!(!s.can_cast("Test Bronze Aegis"));
    let options: Vec<_> = s
        .options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::CastWith { card, .. } => Some(*card),
            _ => None,
        })
        .collect();
    assert_eq!(options, [hand]);
    assert!(player_view(&s.st, B).decision.is_none());
    s.cast_with("Test Bronze Aegis").pass_all();
    assert_eq!(s.st.player(A).life, 24);
}

#[test]
fn cr_107_3b_normal_x_is_still_available_but_free_x_is_zero() {
    let spark = "Name:Test Shimmer\nManaCost:X U\nTypes:Instant\n\
        A:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:You gain X life.";
    let mut sc = setup(&[GATE, spark]);
    sc.cards(A, Battlefield, &["Test Blue Gate", "Island", "Island"]);
    sc.cards(A, Hand, &["Test Shimmer"; 2]);
    let mut s = Script::new(sc.build());
    s.cast_with("Test Shimmer");
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.stack.last().unwrap().x, 0);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 20);
    s.cast("Test Shimmer").x(1).pay().pass_all();
    assert_eq!(s.st.player(A).life, 21);
}

#[test]
fn cr_118_9d_mandatory_additional_payment_survives_free_cast() {
    let spell = AEGIS.replace("LifeAmount$ 4", "Cost$ 9 U Discard<1/Card> | LifeAmount$ 4");
    for spare in [false, true] {
        let mut sc = setup(&[GATE, &spell]);
        sc.card(A, Battlefield, "Test Blue Gate");
        sc.card(A, Hand, "Test Bronze Aegis");
        if spare {
            sc.card(A, Hand, "Island");
        }
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast_with("Test Bronze Aegis"), spare);
        if spare {
            s.cast_with("Test Bronze Aegis");
            assert_eq!(s.options().len(), 1);
            s.st = load_json(&save_json(&s.st)).unwrap();
            s.respond(Response::Pick(vec![0])).pass_all();
            assert!(s.find(A, Graveyard, "Island").is_some());
            assert_eq!(s.st.player(A).life, 24);
        }
    }
}

#[test]
fn cr_611_2c_only_the_exiled_object_is_free_no_normal_cast_and_no_second_price() {
    let spell = AEGIS.replace("9 U", "U");
    let mut sc = setup(&[SCOUT, &spell]);
    sc.cards(A, Battlefield, &["Test Bronze Scout", "Island"]);
    sc.card(A, Library, "Test Bronze Aegis");
    let unrelated = sc.card(A, Exile, "Test Bronze Aegis");
    let mut s = Script::new(sc.build());
    assert!(!s.can_cast_with("Test Bronze Aegis"));
    s.activate("Test Bronze Scout").pass_all();
    assert!(!s.can_cast("Test Bronze Aegis"));
    assert!(!s.has(|_, o| matches!(o,OptionDesc::CastWith{card,..} if *card==unrelated)));
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.cast_with("Test Bronze Aegis").pass_all();
    assert_eq!(s.st.player(A).life, 24);
    assert!(!s.can_cast_with("Test Bronze Aegis"));
}

#[test]
fn cr_305_2_playing_a_land_as_the_only_land_of_the_turn() {
    for already in [false, true] {
        let mut sc = setup(&[SCOUT]);
        sc.card(A, Battlefield, "Test Bronze Scout");
        sc.card(A, Hand, "Island");
        let mut s = Script::new(sc.build());
        if already {
            s.pick("land", |_, o| matches!(o, OptionDesc::PlayLand { .. }));
        }
        s.activate("Test Bronze Scout").pass_all();
        let card = *s.st.zones.exile.last().unwrap();
        assert_eq!(
            s.options().contains(&OptionDesc::PlayLand { card }),
            !already
        );
        if !already {
            s.pick("exiled land", |_, o| o == &OptionDesc::PlayLand { card });
            assert!(s.find(A, Battlefield, "Forest").is_some());
            assert!(!s.has(|_, o| matches!(o, OptionDesc::PlayLand { .. })));
        }
    }
}

#[test]
fn unsupported_limits_zone_permissions_and_cost_filters_stay_blocked() {
    for bad in [
        GATE.replace("WithoutManaCost$ True", "WithoutManaCost$ False"),
        GATE.replace("YouOwn", "OppCtrl"),
        GATE.replace("Hand |", "Graveyard |"),
        GATE.replace("MayPlay$ True", "MayPlay$ True | MayPlayLimit$ 1"),
        SCOUT.replace("Card.IsRemembered", "Card.IsRemembered+Red"),
        SCOUT.replace("MayPlay$ True", "MayPlay$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn cr_611_3b_the_hand_grant_depends_on_the_living_source_and_its_controller() {
    let remove = "Name:Test Frost Break\nManaCost:1\nTypes:Instant\n\
        A:SP$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Destroy target enchantment.";
    let mut sc = setup(&[GATE, AEGIS, remove]);
    sc.cards(A, Hand, &["Test Blue Gate", "Test Bronze Aegis"]);
    let s = Script::new(sc.build());
    assert!(!s.can_cast_with("Test Blue Gate"));
    assert!(!s.can_cast_with("Test Bronze Aegis"));

    let mut sc = setup(&[GATE, AEGIS, remove]);
    sc.card(A, Battlefield, "Test Blue Gate");
    sc.cards(A, Hand, &["Test Frost Break", "Test Bronze Aegis"]);
    sc.card(B, Hand, "Test Bronze Aegis");
    let mut s = Script::new(sc.build());
    assert!(s.can_cast_with("Test Bronze Aegis"));
    s.pass();
    assert_eq!(s.who(), B);
    assert!(!s.can_cast_with("Test Bronze Aegis"));
    s.pass();
    s.cast_with("Test Frost Break")
        .target("Test Blue Gate")
        .pass_all();
    assert!(!s.can_cast_with("Test Bronze Aegis"));
}

#[test]
fn cr_305_1_play_allows_a_land_and_cast_does_not() {
    let scout = SCOUT
        .replace("Card.IsRemembered", "Card.IsRemembered+nonLand")
        .replace("may play", "may cast");
    let mut sc = setup(&[&scout]);
    sc.card(A, Battlefield, "Test Bronze Scout");
    let mut s = Script::new(sc.build());
    s.activate("Test Bronze Scout").pass_all();
    assert!(s.find(A, Exile, "Forest").is_some());
    assert!(!s.has(|_, o| matches!(o, OptionDesc::PlayLand { .. } | OptionDesc::CastWith { .. })));
}

#[test]
fn cr_611_2a_the_exile_permission_expires_at_cleanup() {
    let mut sc = setup(&[SCOUT, AEGIS]);
    sc.card(A, Battlefield, "Test Bronze Scout");
    sc.card(A, Library, "Test Bronze Aegis");
    let mut s = Script::new(sc.build());
    s.activate("Test Bronze Scout").pass_all();
    assert!(s.can_cast_with("Test Bronze Aegis"));
    for _ in 0..80 {
        if s.st.turn.active == B && s.who() == A && s.kind() == ChoiceKind::Priority {
            assert!(s.find(A, Exile, "Test Bronze Aegis").is_some());
            assert!(!s.can_cast_with("Test Bronze Aegis"));
            return;
        }
        if s.kind() == ChoiceKind::Priority {
            s.pass();
        } else {
            s.respond(Response::Pick(vec![]));
        }
    }
    panic!("no priority on next turn");
}

#[test]
fn cr_601_3_even_an_opponents_exiled_card_can_be_cast_at_no_mana() {
    let scout = SCOUT
        .replace(
            "Defined$ You | DigNum$ 1",
            "ValidTgts$ Opponent | DigNum$ 2",
        )
        .replace("ExileOnMoved", "ForgetOnMoved")
        .replace(
            "the top card of your library",
            "the top two cards of target opponent's library",
        )
        .replace(
            "that card without paying its mana cost",
            "those cards without paying their mana costs",
        );
    let mut sc = setup(&[&scout, AEGIS]);
    sc.card(A, Battlefield, "Test Bronze Scout");
    sc.card(B, Library, "Test Bronze Aegis");
    let mut s = Script::new(sc.build());
    s.activate("Test Bronze Scout").target_player(B).pass_all();
    s.cast_with("Test Bronze Aegis");
    let spell = s.st.stack.last().unwrap();
    assert_eq!(spell.controller, A);
    assert_eq!(s.st.object(spell.id).owner, B);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 24);
    assert!(s.find(B, Graveyard, "Test Bronze Aegis").is_some());
    s.pick("also play the other exiled card", |_, o| {
        matches!(o, OptionDesc::PlayLand { .. })
    });
    assert_eq!(s.st.player(A).lands_played_this_turn, 1);
}

#[test]
fn cr_118_9_permission_combines_with_an_independent_permission_to_cast_normally() {
    let flash = "Name:Test Geyser\nManaCost:0\nTypes:Sorcery\n\
        A:SP$ Dig | Defined$ You | DigNum$ 1 | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ Normal | SpellDescription$ Text.\n\
        SVar:Normal:DB$ Effect | RememberObjects$ RememberedCard | StaticAbilities$ Paid | ForgetOnMoved$ Exile | SubAbility$ Free\n\
        SVar:Paid:Mode$ Continuous | MayPlay$ True | Affected$ Card.IsRemembered | AffectedZone$ Exile | Description$ Text.\n\
        SVar:Free:DB$ Effect | RememberObjects$ RememberedCard | StaticAbilities$ Without | ForgetOnMoved$ Exile | ConditionDefined$ Self | ConditionPresent$ Card.wasCastFromGraveyard | ConditionCompare$ EQ1 | SubAbility$ Cleanup\n\
        SVar:Without:Mode$ Continuous | MayPlay$ True | MayPlayWithoutManaCost$ True | Affected$ Card.IsRemembered | AffectedZone$ Exile | Description$ Text.\n\
        SVar:Cleanup:DB$ Cleanup | ClearRemembered$ True\nK:Flashback:0\nOracle:Text.";
    let spell = AEGIS.replace("9 U", "U");
    for zone in [Hand, Graveyard] {
        let mut sc = setup(&[flash, &spell]);
        sc.card(A, Battlefield, "Island");
        sc.card(A, zone, "Test Geyser");
        sc.card(A, Library, "Test Bronze Aegis");
        let mut s = Script::new(sc.build());
        if zone == Hand {
            s.cast("Test Geyser");
        } else {
            s.cast_with("Test Geyser");
        }
        s.pass_all();
        assert!(s.can_cast("Test Bronze Aegis"));
        assert_eq!(s.can_cast_with("Test Bronze Aegis"), zone == Graveyard);
    }
}
