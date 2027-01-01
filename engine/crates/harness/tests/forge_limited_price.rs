//! D-517. See docs/rules-notes/d517-limited-price.md.
use engine_core::decision::PriceRoute;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Exile, Graveyard, Hand, Library};
use engine_core::{ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, player_view};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const CLOCK: &str = "Name:Test Marker\nManaCost:2\nTypes:Enchantment\n\
S:Mode$ Continuous | MayPlay$ True | MayPlayAltManaCost$ 0 | MayPlayLimit$ 1 | MayPlayDontGrantZonePermissions$ True | Affected$ Card.nonLand+cmcLEX | AffectedZone$ Hand,Graveyard,Library,Exile,Command | Description$ Text.\n\
SVar:X:Count$CardCounters.TIME\nOracle:Text.";
const LENS: &str = "Name:Test Lens\nManaCost:3\nTypes:Enchantment\n\
S:Mode$ Continuous | Affected$ Card.TopLibrary+YouCtrl | AffectedZone$ Library | MayLookAt$ You | MayPlay$ True | Description$ Text.\n\
S:Mode$ Continuous | MayPlay$ True | MayPlayWithoutManaCost$ True | MayPlayLimit$ 1 | MayPlayDontGrantZonePermissions$ True | Affected$ Card.nonLand+TopLibrary+YouCtrl,Card.nonLand+YouOwn | AffectedZone$ Library,Hand | Condition$ PlayerTurn | Description$ Text.\nOracle:Text.";
const POST: &str = "Name:Test Post\nManaCost:1\nTypes:Artifact\n\
S:Mode$ Continuous | MayPlay$ True | MayPlayAltManaCost$ 0 | MayPlayLimit$ 1 | MayPlayDontGrantZonePermissions$ True | Affected$ Card.nonLand+Colorless+YouOwn | AffectedZone$ Hand | Description$ Text.\nOracle:Text.";
const SEAL: &str = "Name:Test Seal\nManaCost:4\nTypes:Creature Demon\nPT:4/4\n\
S:Mode$ Continuous | Condition$ PlayerTurn | Affected$ Card.Enchantment+YouCtrl+nonLand | MayPlayLimit$ 1 | MayPlay$ True | MayPlayAltManaCost$ PayLife<ConvertedManaCost> | MayPlayDontGrantZonePermissions$ True | AffectedZone$ Hand,Graveyard,Exile,Library,Command | Description$ Text.\nOracle:Text.";
const KEY: &str = "Name:Test Key\nManaCost:4\nTypes:Enchantment Creature Bird\nPT:2/2\nOracle:";
const GIFT: &str = "Name:Test Breeze\nManaCost:X U\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:You gain X life.";
const SPLICED: &str = "Name:Test Night\nManaCost:U\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nAlternateMode:Split\nOracle:Text.\n\nALTERNATE\n\nName:Test Day\nManaCost:4 W\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:Text.";
const DOOR: &str = "Name:Test Door\nManaCost:1\nTypes:Artifact\n\
S:Mode$ Continuous | Affected$ Creature.YouOwn+nonLand | Condition$ PlayerTurn | MayPlay$ True | MayPlayLimit$ 1 | MayPlayText$ Creature | EffectZone$ Battlefield | AffectedZone$ Graveyard | Description$ Text.\nOracle:Text.";
const AWAY: &str = "Name:Test Distant\nManaCost:1\nTypes:Enchantment\n\
S:Mode$ Continuous | MayPlay$ True | MayPlayAltManaCost$ 0 | MayPlayLimit$ 1 | MayPlayDontGrantZonePermissions$ True | Affected$ Card.YouCtrl+nonLand | AffectedZone$ Exile | Description$ Text.\nOracle:Text.";
const PLAY: &str = "Name:Test Expose\nManaCost:0\nTypes:Instant\n\
A:SP$ Dig | Defined$ You | DigNum$ 1 | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ PlayIt | SpellDescription$ Text.\n\
SVar:PlayIt:DB$ Play | Defined$ Remembered | Controller$ You | Optional$ True | SubAbility$ Clear\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Exile the top card of your library. You may play that card now.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(
            &[
                CLOCK, LENS, POST, SEAL, KEY, GIFT, SPLICED, DOOR, AWAY, PLAY,
            ],
            &[],
        ),
        517,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 16);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn limited(s: &Script) -> Vec<(ObjectId, ObjectId)> {
    s.options()
        .iter()
        .filter_map(|o| {
            if let OptionDesc::LimitedCast { source, card, .. } = o {
                Some((*source, *card))
            } else {
                None
            }
        })
        .collect()
}
#[test]
fn cr_118_9a_choose_between_sources_and_share_a_limit_across_zones() {
    let mut sc = setup();
    let lens = sc.card(A, Battlefield, "Test Lens");
    let post = sc.card(A, Battlefield, "Test Post");
    let top = sc.card(A, Library, "Test Key");
    let hand = sc.card(A, Hand, "Test Key");
    sc.card(A, Hand, "Test Breeze");
    let mut s = Script::new(sc.build());
    assert!(limited(&s).contains(&(lens, hand)) && limited(&s).contains(&(post, hand)));
    assert!(limited(&s).contains(&(lens, top)) && !limited(&s).contains(&(post, top)));
    assert!(player_view(&s.st, B).decision.is_none());
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pick(
            "top",
            |_, o| matches!(o,OptionDesc::LimitedCast{source,card,..}if *source==lens&&*card==top),
        );
        assert_eq!(
            g.count(|e| matches!(e,Event::PriceChosen{source,..}if *source==lens)),
            1
        );
        g.pass_all();
        assert_eq!(limited(g), [(post, hand)]);
        g.pick("post", |_, o| matches!(o, OptionDesc::LimitedCast { .. }))
            .pass_all();
        assert!(limited(g).is_empty());
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}
#[test]
fn cr_709_3_compare_only_the_announced_half_and_cast_on_an_opponents_turn() {
    let mut sc = setup();
    sc.turn(B, Step::PrecombatMain);
    let source = sc.card(A, Battlefield, "Test Marker");
    sc.counters(source, card_model::CounterKind::TIME, 1);
    sc.card(A, Battlefield, "Test Lens");
    sc.card(A, Hand, "Test Night // Test Day");
    let mut s = Script::new(sc.build());
    s.pass();
    assert_eq!(limited(&s).len(), 1);
    s.pick(
        "one",
        |_, o| matches!(o,OptionDesc::LimitedCast{source:id,..}if *id==source),
    )
    .pass_all();
    assert_eq!(s.st.player(A).life, 21);
}
#[test]
fn cr_107_3b_x_is_zero_and_an_identical_source_has_its_own_limit() {
    let mut sc = setup();
    let first = sc.card(A, Battlefield, "Test Marker");
    let second = sc.card(A, Battlefield, "Test Marker");
    for id in [first, second] {
        sc.counters(id, card_model::CounterKind::TIME, 4);
    }
    sc.cards(A, Hand, &["Test Breeze"; 2]);
    let mut s = Script::new(sc.build());
    assert_eq!(limited(&s).len(), 4);
    s.pick(
        "one",
        |_, o| matches!(o,OptionDesc::LimitedCast{source,..}if *source==first),
    );
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.stack[0].x, 0);
    assert_eq!(limited(&s).len(), 1);
    assert_eq!(limited(&s)[0].0, second);
}
#[test]
fn cr_601_2a_use_the_graveyard_permission_and_pay_life_separately() {
    for life in [3, 5] {
        let mut sc = setup();
        sc.life(A, life);
        sc.cards(A, Battlefield, &["Test Seal", "Test Door"]);
        sc.card(A, Graveyard, "Test Key");
        sc.card(A, Exile, "Test Key");
        let mut s = Script::new(sc.build());
        assert_eq!(limited(&s).len(), usize::from(life == 5));
        if life == 5 {
            s.pick("both", |_, o| {
                matches!(
                    o,
                    OptionDesc::LimitedCast {
                        route: PriceRoute::Graveyard { .. },
                        ..
                    }
                )
            })
            .pass_all();
            assert_eq!(s.st.player(A).life, 1);
            assert_eq!(s.st.used_play_rules.len(), 2);
        }
    }
}
#[test]
fn cr_608_2g_a_price_for_exiled_spells_cannot_cast_them_by_itself() {
    let mut sc = setup();
    sc.card(A, Battlefield, "Test Distant");
    sc.card(A, Exile, "Test Key");
    sc.card(A, Library, "Test Key");
    sc.card(A, Hand, "Test Expose");
    let mut s = Script::new(sc.build());
    assert!(limited(&s).is_empty());
    s.cast("Test Expose").pass_all();
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: false, .. }));
    assert_eq!(s.options().len(), 1);
    s.pick("zero", |_, o| matches!(o, OptionDesc::LimitedCast { .. }))
        .pass_all();
    assert!(s.find(A, Battlefield, "Test Key").is_some());
}
#[test]
fn reject_unmodeled_limits_areas_and_costs() {
    for bad in [
        CLOCK.replace("TIME", "P1P1"),
        POST.replace("Cost$ 0", "Cost$ 1"),
        LENS.replace("Limit$ 1", "Limit$ 2"),
        SEAL.replace("Condition$ PlayerTurn | ", ""),
        AWAY.replace("Permissions$ True", "Permissions$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
