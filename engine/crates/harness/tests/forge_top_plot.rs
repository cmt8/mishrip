//! D-1717. See docs/rules-notes/d1717-top-plot.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const EYE: &str = "Name:Test River Eye\nManaCost:3\nTypes:Artifact\n\
 S:Mode$ Continuous | AffectedZone$ Library | Affected$ Card.TopLibrary+YouCtrl | MayLookAt$ You | Description$ Text.\n\
 S:Mode$ Continuous | AffectedZone$ Library | Affected$ Card.TopLibrary+YouCtrl | AddKeyword$ Plot:CardManaCost | Description$ Text.\n\
 S:Mode$ PlotZone | ValidCard$ Card.TopLibrary+YouCtrl+nonLand | Description$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test River Fox\nManaCost:G\nTypes:Creature Fox\nPT:2/2\nA:AB$ Mana | Cost$ T | Produced$ G | SpellDescription$ Text.\nOracle:Text.";
const KIT: &str = "Name:Test River Kit\nManaCost:1\nTypes:Creature Fox\nPT:1/2\n\
 S:Mode$ Continuous | Affected$ Card.TopLibrary+YouCtrl | AffectedZone$ Library | MayLookAt$ Player | Description$ Text.\n\
 S:Mode$ Continuous | Affected$ Fox.TopLibrary+YouCtrl+nonLand | AffectedZone$ Library | MayPlay$ True | Description$ Text.\n\
 S:Mode$ Continuous | TopCardOfLibraryIs$ Fox | AffectedDefined$ Self | EffectZone$ Battlefield | GainsAbilitiesOf$ Fox.TopLibrary+YouCtrl | GainsAbilitiesOfZones$ Library | Description$ Text.\nOracle:Text.";
const STONE: &str = "Name:Test River Stone\nManaCost:2\nTypes:Artifact\nK:Plot:1\nOracle:Plot {1}";
const MAP: &str = "Name:Test River Map\nManaCost:2\nTypes:Artifact\n\
 S:Mode$ ReduceCost | Activator$ You | ValidSpell$ Static.Plotting | AffectedZone$ Hand | Amount$ 2\nOracle:Text.";
const BURST: &str = "Name:Test River Burst\nManaCost:X G\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
const RAIN: &str = "Name:Test Long Rain\nManaCost:no cost\nTypes:Sorcery\nColors:green\nK:Suspend:2:G\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const ERASE: &str = "Name:Test Dry Air\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    for card in [EYE, KIT, FOX, STONE, MAP, BURST, RAIN, ERASE] {
        assert!(
            forge_test_blockers(card).is_empty(),
            "{card} {:?}",
            forge_test_blockers(card)
        );
    }
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[EYE, KIT, FOX, STONE, MAP, BURST, RAIN, ERASE], &[]),
        1717,
    );
    for p in [A, B] {
        sc.library(p, "Island", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn prices(s: &Script, id: ObjectId) -> Vec<String> {
    s.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::Plot { card, cost } if *card == id => Some(cost.to_text()),
            _ => None,
        })
        .collect()
}
fn next_main(s: &mut Script) {
    let turn = s.st.turn.turn_number;
    for _ in 0..128 {
        if s.st.turn.active == A
            && s.st.turn.turn_number != turn
            && s.st.turn.step == Step::PrecombatMain
            && s.kind() == ChoiceKind::Priority
        {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            other => panic!("{other:?}"),
        };
    }
    panic!("missing next turn");
}
#[test]
fn exile_before_payment_keep_the_next_card_private_then_cast_without_the_grant() {
    let mut sc = scene();
    let eye = sc.card(A, Battlefield, "Test River Eye");
    sc.card(A, Battlefield, "Forest");
    let next = sc.card(A, Library, "Test River Stone");
    let fox = sc.card(A, Library, "Test River Fox");
    sc.card(A, Hand, "Test Dry Air");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(eye)).join(" ");
    assert!(
        text.contains("may look at the top card") && text.contains("plot nonland cards"),
        "{text}"
    );
    assert_eq!(prices(&s, fox), ["{G}"]);
    assert!(prices(&s, next).is_empty());
    assert_eq!(
        player_view(&s.st, A).players[0]
            .library_top
            .as_ref()
            .unwrap()
            .id,
        fox
    );
    assert!(player_view(&s.st, B).players[0].library_top.is_none());
    s.pick(
        "plot",
        |_, o| matches!(o,OptionDesc::Plot{card,..}if *card==fox),
    );
    assert_eq!(s.kind(), ChoiceKind::PayMana);
    let exiled = s.find(A, Exile, "Test River Fox").unwrap();
    assert!(s.st.object(exiled).special_exile.is_none());
    for viewer in [A, B] {
        assert!(player_view(&s.st, viewer).players[0].library_top.is_none());
    }
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pay();
        assert_eq!(
            g.count(|e| matches!(e,Event::Plotted{object} if *object==exiled)),
            1
        );
        assert!(g.st.stack.is_empty());
        assert_eq!(
            player_view(&g.st, A).players[0]
                .library_top
                .as_ref()
                .unwrap()
                .id,
            next
        );
        assert!(player_view(&g.st, B).players[0].library_top.is_none());
        assert!(!g.can_cast_with("Test River Fox"));
        g.cast("Test Dry Air").target_object(eye).pass_all();
        assert!(player_view(&g.st, A).players[0].library_top.is_none());
        next_main(g);
        g.cast_with("Test River Fox").pay().pass_all();
        assert!(g.find(A, Battlefield, "Test River Fox").is_some());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn two_prices_one_action_per_price_and_no_discount_from_hand() {
    let mut sc = scene();
    sc.cards(
        A,
        Battlefield,
        &[
            "Test River Eye",
            "Test River Eye",
            "Test River Map",
            "Island",
            "Island",
        ],
    );
    let top = sc.card(A, Library, "Test River Stone");
    let hand = sc.card(A, Hand, "Test River Stone");
    sc.card(A, Hand, "Test Dry Air");
    let mut s = Script::new(sc.build());
    assert_eq!(prices(&s, top), ["{2}", "{1}"]);
    assert_eq!(prices(&s, hand), ["{0}"]);
    s.cast("Test Dry Air").target("Test River Map");
    assert!(prices(&s, top).is_empty());
    s.pass_all();
    s.pick(
        "printed",
        |_, o| matches!(o,OptionDesc::Plot{card,cost}if *card==top && cost.to_text()=="{1}"),
    )
    .pay();
    assert!(s.find(A, Exile, "Test River Stone").is_some());
    assert!(s.find(A, Hand, "Test River Stone").is_some());
}
#[test]
fn only_nonlands_with_a_payable_price_and_x_is_zero() {
    for (name, expected) in [
        ("Test River Burst", vec!["{G}"]),
        ("Test Long Rain", vec![]),
        ("Island", vec![]),
    ] {
        let mut sc = scene();
        sc.cards(A, Battlefield, &["Test River Eye", "Forest"]);
        let card = sc.card(A, Library, name);
        let s = Script::new(sc.build());
        assert_eq!(prices(&s, card), expected);
    }
}
#[test]
fn neither_the_old_nor_new_top_card_can_supply_mana_during_payment() {
    for land in [false, true] {
        let mut sc = scene();
        sc.card(A, Battlefield, "Test River Eye");
        let kit = sc.card(A, Battlefield, "Test River Kit");
        if land {
            sc.card(A, Battlefield, "Forest");
        }
        let next = sc.card(A, Library, "Test River Fox");
        let old = sc.card(A, Library, "Test River Fox");
        let mut s = Script::new(sc.build());
        let donor = |g: &Script| {
            chars(&g.st, kit)
                .abilities
                .iter()
                .find_map(|a| a.gained_from)
        };
        assert_eq!(donor(&s), Some(old.0));
        assert_eq!(prices(&s, old).len(), usize::from(land));
        if land {
            s.pick(
                "plot",
                |_, o| matches!(o,OptionDesc::Plot{card,..}if *card==old),
            );
            assert_eq!(donor(&s), None);
            assert!(player_view(&s.st, B).players[0].library_top.is_none());
            s.pay();
            assert_eq!(donor(&s), Some(next.0));
        }
    }
}
#[test]
fn reject_incomplete_grants_other_cards_and_extra_conditions() {
    for bad in [
        EYE.replace("MayLookAt$ You", "MayLookAt$ Player"),
        EYE.replace("Plot:CardManaCost", "Plot:1"),
        EYE.replace("+nonLand", ""),
        EYE.replace("Mode$ PlotZone", "Mode$ PlotZone | Condition$ Metalcraft"),
        EYE.replace("Library | Affected$", "Library | Affected$ Creature,"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
