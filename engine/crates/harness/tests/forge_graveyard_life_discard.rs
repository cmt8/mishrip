//! D-2719. Life and a discard are additional costs of one permission only.
use card_model::{CounterKind as C, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, decision::PriceRoute, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Dusky Wings";
const WINGS: &str = "Name:Test Dusky Wings\nManaCost:1 B B\nTypes:Enchantment Aura\nK:Enchant:Creature\n\
S:Mode$ Continuous | AffectedDefined$ Enchanted | Affected$ Creature | AddPower$ 3 | AddToughness$ 1 | AddKeyword$ Flying | AddType$ Demon | Description$ Text.\n\
S:Mode$ Continuous | Affected$ Card.Self | MayPlay$ True | AffectedZone$ Graveyard | EffectZone$ Graveyard | RaiseCost$ PayLife<3> Discard<1/Card> | Description$ Text.\nOracle:Text.";
const MOUSE: &str = "Name:Test Cave Mouse\nManaCost:1\nTypes:Creature Mouse\nPT:1/2\nOracle:Text.";
const STOP: &str = "Name:Test Ivory Tile\nManaCost:2\nTypes:Artifact\nS:Mode$ CantChangeLife | ValidPlayer$ You | Description$ Text.\nOracle:Text.";
const DUST: &str = "Name:Test Dry Dust\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const GATE: &str = "Name:Test Cave Door\nManaCost:3\nTypes:Artifact\nS:Mode$ Continuous | Affected$ Aura.YouOwn,Equipment.YouOwn | Condition$ PlayerTurn | MayPlay$ True | MayPlayLimit$ 1 | EffectZone$ Battlefield | AffectedZone$ Graveyard | Description$ Text.\nOracle:Text.";
const FREE: &str = "Name:Test Cave Sale\nManaCost:3\nTypes:Enchantment\nS:Mode$ Continuous | MayPlay$ True | MayPlayAltManaCost$ 0 | MayPlayLimit$ 1 | MayPlayDontGrantZonePermissions$ True | Affected$ Card.nonLand+cmcLEX | AffectedZone$ Hand,Graveyard,Library,Exile,Command | Description$ Text.\nSVar:X:Count$CardCounters.TIME\nOracle:Text.";
const SHOP: &str = "Name:Test Cave Market\nManaCost:4\nTypes:Creature Demon\nPT:4/4\nS:Mode$ Continuous | Condition$ PlayerTurn | Affected$ Card.Enchantment+YouCtrl+nonLand | MayPlayLimit$ 1 | MayPlay$ True | MayPlayAltManaCost$ PayLife<ConvertedManaCost> | MayPlayDontGrantZonePermissions$ True | AffectedZone$ Hand,Graveyard,Exile,Library,Command | Description$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[WINGS, MOUSE, STOP, DUST, GATE, FREE, SHOP], &[]),
        2719,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Swamp", 10);
    }
    sc
}
fn own(o: &OptionDesc) -> bool {
    matches!(o, OptionDesc::CastWithLifeAndDiscard { .. })
}
#[test]
fn own_permission_requires_life_mana_a_target_a_discard_and_ordinary_timing() {
    for (life, mana, card, target, blocked, step, ok) in [
        (4, 3, true, true, false, Step::PrecombatMain, true),
        (3, 3, true, true, false, Step::PrecombatMain, true),
        (2, 3, true, true, false, Step::PrecombatMain, false),
        (4, 2, true, true, false, Step::PrecombatMain, false),
        (4, 3, false, true, false, Step::PrecombatMain, false),
        (4, 3, true, false, false, Step::PrecombatMain, false),
        (4, 3, true, true, true, Step::PrecombatMain, false),
        (4, 3, true, true, false, Step::Upkeep, false),
    ] {
        let mut sc = scene();
        sc.turn(A, step);
        sc.life(A, life);
        sc.card(A, Graveyard, NAME);
        sc.cards(A, Battlefield, &["Swamp"; 3][..mana]);
        if card {
            sc.card(A, Hand, "Forest");
        }
        if target {
            sc.card(B, Battlefield, "Test Cave Mouse");
        }
        if blocked {
            sc.card(A, Battlefield, "Test Ivory Tile");
        }
        let s = Script::new(sc.build());
        assert!(!s.can_cast(NAME));
        assert_eq!(
            s.has(|_, o| own(o)),
            ok,
            "{life} {mana} {card} {target} {blocked} {step:?}"
        );
    }
}
#[test]
fn pay_then_attach_and_replay_the_discard() {
    let mut sc = scene();
    sc.card(A, Graveyard, NAME);
    sc.cards(A, Hand, &["Forest", "Island"]);
    sc.cards(A, Battlefield, &["Swamp"; 3]);
    let mouse = sc.card(A, Battlefield, "Test Cave Mouse");
    let mut s = Script::new(sc.build());
    let id = s.find(A, Graveyard, NAME).unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("paying 3 life and discarding a card"),
        "{text}"
    );
    s.pick("own graveyard price", |_, o| own(o))
        .target_object(mouse)
        .pay();
    assert_eq!(s.kind(), ChoiceKind::Discard);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.respond(Response::Pick(vec![0])).pay();
        assert_eq!(g.st.player(A).life, 37);
        assert!(g.find(A, Graveyard, "Forest").is_some());
        assert!(g.find(A, Hand, "Island").is_some());
        g.pass_all();
        let c = chars(&g.st, mouse);
        assert_eq!((c.power, c.toughness), (Some(4), Some(3)));
        assert!(c.has(Keyword::Flying) && c.has_subtype("Demon"));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn an_independent_permission_or_hand_cast_bypasses_the_extra_cost() {
    for from_hand in [false, true] {
        let mut sc = scene();
        sc.cards(A, Battlefield, &["Swamp"; 3]);
        sc.card(A, Battlefield, "Test Cave Door");
        sc.card(A, Battlefield, "Test Cave Mouse");
        sc.card(A, if from_hand { Hand } else { Graveyard }, NAME);
        sc.card(A, Hand, "Island");
        let mut s = Script::new(sc.build());
        assert_eq!(s.has(|_, o| own(o)), !from_hand);
        if from_hand {
            s.cast(NAME);
        } else {
            s.pick("another permission", |_, o| {
                matches!(o, OptionDesc::ZoneCast { .. })
            });
        }
        s.target("Test Cave Mouse").pay().pass_all();
        assert!(s.find(A, Battlefield, NAME).is_some());
        assert_eq!(s.st.player(A).life, 40);
        assert!(s.find(A, Hand, "Island").is_some());
    }
}
#[test]
fn another_mana_price_retains_the_additional_cost_and_checks_the_combined_life_payment() {
    for (free, life, card, ok) in [
        (true, 4, true, true),
        (true, 4, false, false),
        (false, 5, true, false),
        (false, 7, true, true),
    ] {
        let mut sc = scene();
        sc.life(A, life);
        sc.card(A, Graveyard, NAME);
        sc.card(A, Battlefield, "Test Cave Mouse");
        if card {
            sc.card(A, Hand, "Forest");
        }
        if free {
            let id = sc.card(A, Battlefield, "Test Cave Sale");
            sc.counters(id, C::TIME, 3);
        } else {
            sc.card(A, Battlefield, "Test Cave Market");
        }
        let mut s = Script::new(sc.build());
        let priced = |o: &OptionDesc| {
            matches!(
                o,
                OptionDesc::LimitedCast {
                    route: PriceRoute::LifeAndDiscard { .. },
                    ..
                }
            )
        };
        assert!(!s.has(|_, o| own(o)));
        assert_eq!(s.has(|_, o| priced(o)), ok, "{free} {life} {card}");
        if ok {
            s.pick("limited price", |_, o| priced(o))
                .target("Test Cave Mouse");
            s.respond(Response::Pick(vec![0])).pay().pass_all();
            assert_eq!(s.st.player(A).life, 1);
            assert!(s.find(A, Battlefield, NAME).is_some());
            assert!(s.find(A, Graveyard, "Forest").is_some());
        }
    }
}
#[test]
fn an_illegal_sole_target_does_not_refund_the_price_or_exile_the_aura() {
    let mut sc = scene();
    sc.cards(A, Battlefield, &["Swamp"; 3]);
    sc.card(A, Graveyard, NAME);
    sc.card(A, Battlefield, "Test Cave Mouse");
    sc.card(A, Hand, "Forest");
    sc.card(B, Hand, "Test Dry Dust");
    let mut s = Script::new(sc.build());
    s.pick("own price", |_, o| own(o))
        .target("Test Cave Mouse")
        .pay()
        .respond(Response::Pick(vec![0]))
        .pay();
    s.pass()
        .cast("Test Dry Dust")
        .target("Test Cave Mouse")
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(A).life, 37);
    assert!(s.find(A, Graveyard, NAME).is_some());
    assert!(s.find(A, Graveyard, "Forest").is_some());
}
#[test]
fn restrictions_and_unrecognized_costs_do_not_create_a_permission() {
    for bad in [
        WINGS.replace("EffectZone$ Graveyard", "EffectZone$ Hand"),
        WINGS.replace("Discard<1/Card>", "Discard<1/Creature>"),
        WINGS.replace("Discard<1/Card>", "Discard<2/Card>"),
        WINGS.replace("Discard<1/Card>", "Discard<1/Random>"),
        WINGS.replace("PayLife<3>", "PayLife<3> 1"),
        WINGS.replace("PayLife<3>", ""),
        WINGS.replace("PayLife<3>", "PayLife<4294967295>"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
