//! D-2428. A turn-long casting ban and private permission on one opposing library.
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response,
    client::Seat,
    layers::controller_of,
    player_view, seat_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Graveyard, Hand, Library},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WATCH: &str = "Name:Test Hidden Map\nManaCost:0\nTypes:Creature Scout\nPT:1/3\n\
    T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | Execute$ Borrow | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
    SVar:Borrow:DB$ Effect | ValidTgts$ Opponent | StaticAbilities$ Hush,See,Play | RememberObjects$ Targeted\n\
    SVar:Hush:Mode$ CantBeCast | ValidCard$ Card | Caster$ Player.IsRemembered\n\
    SVar:See:Mode$ Continuous | Affected$ Card.TopLibrary+RememberedPlayerCtrl | AffectedZone$ Library | MayLookAt$ You\n\
    SVar:Play:Mode$ Continuous | Affected$ Card.TopLibrary+RememberedPlayerOwn | AffectedZone$ Library | MayPlay$ True | MayPlayIgnoreType$ True\n\
    Oracle:At the beginning of your upkeep, choose target opponent. Until end of turn, they can't cast spells, you may look at the top card of their library any time, you may play the top card of their library, and you may spend mana as though it were mana of any color to cast spells this way.";
const WARD: &str = "Name:Test Hidden Shield\nManaCost:0\nTypes:Enchantment\nK:Flash\nS:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Hidden Thorn\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const RED: &str =
    "Name:Test Red Leaf\nManaCost:R\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3\nOracle:Text.";
const COLORLESS: &str =
    "Name:Test Grey Leaf\nManaCost:C\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2\nOracle:Text.";
const NOW: &str =
    "Name:Test Fast Leaf\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1\nOracle:Text.";
const LATER: &str =
    "Name:Test Slow Leaf\nManaCost:0\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 1\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[WATCH, WARD, KILL, RED, COLORLESS, NOW, LATER], &[]),
        2428,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 12);
        sc.card(p, Battlefield, "Forest");
    }
    sc.turn(C, Step::End);
    sc.card(A, Battlefield, "Test Hidden Map");
    sc.card(A, Hand, "Test Red Leaf");
    sc.cards(
        B,
        Hand,
        &["Test Hidden Shield", "Test Fast Leaf", "Test Hidden Thorn"],
    );
    sc.card(C, Hand, "Test Fast Leaf");
    sc
}
fn trigger(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    s.pass_all().target_player(B);
    assert_eq!(s.st.turn.step, Step::Upkeep);
    assert_eq!(s.st.stack.len(), 1);
    check(&s, None);
    s
}

fn check(s: &Script, expected: Option<ObjectId>) {
    let top = |seat| {
        seat_view(&s.st, seat).players[B.index()]
            .library_top
            .as_ref()
            .map(|v| v.id)
    };
    assert_eq!(
        player_view(&s.st, A).players[B.index()]
            .library_top
            .as_ref()
            .map(|v| v.id),
        expected
    );
    for p in [B, C] {
        assert!(
            player_view(&s.st, p).players[B.index()]
                .library_top
                .is_none()
        );
    }
    assert_eq!(top(Seat::Spectator), None);
    assert!(
        player_view(&s.st, A).players[C.index()]
            .library_top
            .is_none()
    );
}
fn until(s: &mut Script, p: PlayerId, step: Step) {
    for _ in 0..150 {
        if s.st.turn.active == p
            && s.st.turn.step == step
            && s.who() == p
            && s.kind() == ChoiceKind::Priority
        {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            kind => panic!("unexpected {kind:?}"),
        };
    }
    panic!("missing step {step:?}");
}

// CR 401.5, 601.2. Only the grant holder sees the top card, and
// a replacement top card stays hidden through mana payment.
#[test]
fn current_top_changes_privately_and_any_color_is_not_colorless() {
    let mut sc = setup();
    sc.card(A, Battlefield, "Forest");
    let next = sc.card(B, Library, "Test Grey Leaf");
    let top = sc.card(B, Library, "Test Red Leaf");
    let mut s = trigger(sc);
    s.pass_all();
    check(&s, Some(top));
    assert!(player_view(&s.st, B).decision.is_none());
    assert!(seat_view(&s.st, Seat::Spectator).decision.is_none());
    assert_eq!(
        s.options()
            .iter()
            .filter(|o| matches!(o,OptionDesc::CastSpell{card} if s.name(*card)=="Test Red Leaf"))
            .count(),
        1
    );
    s.cast("Test Red Leaf");
    assert_eq!(s.kind(), ChoiceKind::PayMana);
    check(&s, None);
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut loaded] {
        game.pay();
        check(game, Some(next));
        assert_eq!(game.st.stack[0].controller, A);
        assert!(!game.can_cast("Test Grey Leaf"));
        assert!(!game.can_cast("Test Red Leaf"));
        game.pass_all();
        assert_eq!(game.st.player(A).life, 43);
        assert!(game.find(B, Graveyard, "Test Red Leaf").is_some());
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
}

// CR 608.2b. Hexproof acquired in response prevents the whole
// effect. Both the spell ban and the linked access are absent.
#[test]
fn an_illegal_target_is_neither_silenced_nor_seen() {
    let mut sc = setup();
    sc.card(B, Library, "Test Fast Leaf");
    let mut s = trigger(sc);
    s.pass();
    assert!(s.can_cast("Test Fast Leaf"));
    s.cast("Test Hidden Shield").pass_all().pass_all();
    check(&s, None);
    assert!(!s.can_cast("Test Fast Leaf"));
    s.pass();
    assert!(s.can_cast("Test Fast Leaf"));
}

// CR 611.2a. Removing the source does not counter its ability.
// After resolution the ban applies only to the targeted opponent.
#[test]
fn source_departure_preserves_the_grant_which_expires_at_cleanup() {
    let mut sc = setup();
    let top = sc.card(B, Library, "Test Fast Leaf");
    let mut s = trigger(sc);
    s.pass()
        .cast("Test Hidden Thorn")
        .target("Test Hidden Map")
        .pass_all()
        .pass_all();
    assert!(s.find(A, Graveyard, "Test Hidden Map").is_some());
    check(&s, Some(top));
    assert!(player_view(&s.st, B).decision.is_none());
    assert!(seat_view(&s.st, Seat::Spectator).decision.is_none());
    assert!(s.can_cast("Test Fast Leaf"));
    s.pass();
    assert!(!s.can_cast("Test Fast Leaf"));
    s.pass();
    assert!(s.can_cast("Test Fast Leaf"));
    until(&mut s, B, Step::Upkeep);
    check(&s, None);
    assert!(s.can_cast("Test Fast Leaf"));
}

#[test]
fn a_sorcery_and_a_land_keep_their_normal_timing_and_limit() {
    let mut sc = setup();
    let lower = sc.card(B, Library, "Swamp");
    let land = sc.card(B, Library, "Island");
    let top = sc.card(B, Library, "Test Slow Leaf");
    let mut s = trigger(sc);
    s.pass_all();
    check(&s, Some(top));
    assert!(player_view(&s.st, B).decision.is_none());
    assert!(seat_view(&s.st, Seat::Spectator).decision.is_none());
    assert!(!s.can_cast("Test Slow Leaf"));
    until(&mut s, A, Step::PrecombatMain);
    s.cast("Test Slow Leaf").pass_all();
    check(&s, Some(land));
    s.pick("opposing land", |_, o| {
        *o == OptionDesc::PlayLand { card: land }
    });
    let island = s.find(B, Battlefield, "Island").unwrap();
    assert_eq!(controller_of(&s.st, island), A);
    check(&s, Some(lower));
    assert!(!s.options().contains(&OptionDesc::PlayLand { card: lower }));
    assert_eq!(s.st.player(A).lands_played_this_turn, 1);
}

#[test]
fn a_different_owner_spending_rule_or_lifetime_stays_blocked() {
    for bad in [
        WATCH.replace("RememberedPlayerOwn", "YouCtrl"),
        WATCH.replace("RememberedPlayerCtrl", "YouCtrl"),
        WATCH.replace("mana of any color", "mana of any type"),
        WATCH.replace("MayPlayIgnoreType$ True", "MayPlayIgnoreType$ False"),
        WATCH.replace("ValidTgts$ Opponent", "ValidTgts$ Player"),
        WATCH.replace(
            "RememberObjects$ Targeted",
            "RememberObjects$ Targeted | Duration$ Permanent",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
