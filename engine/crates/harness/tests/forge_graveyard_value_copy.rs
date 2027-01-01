//! D-788. Graveyard copy activations announce only payable, targetable X.
use card_model::{CounterKind, Keyword, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId,
    layers::chars,
    stack::Target,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Graveyard, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Quiet Shape";
const SHAPE: &str = "Name:Test Quiet Shape\nManaCost:1\nTypes:Creature Shapeshifter\nPT:1/1\n\
A:AB$ Clone | Cost$ X | ValidTgts$ Creature.YouOwn+cmcEQX | TgtZone$ Graveyard | SorcerySpeed$ True | GainThisAbility$ True | AddKeywords$ Flying | SpellDescription$ Text.\n\
SVar:X:Count$xPaid\nOracle:Text.";
const FOX: &str = "Name:Test Tiny Fox\nManaCost:0\nTypes:Creature Fox\nPT:1/2\nOracle:";
const CAT: &str = "Name:Test Fierce Cat\nManaCost:2\nTypes:Creature Cat\nPT:3/1\nOracle:";
const BEAR: &str = "Name:Test Great Bear\nManaCost:4\nTypes:Creature Bear\nPT:4/5\nOracle:";
const VANISH: &str = "Name:Test Clear Air\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
fn setup(step: Step, n: usize) -> (Scenario, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SHAPE, FOX, CAT, BEAR, VANISH], &[]),
        788,
    );
    sc.turn(A, step);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    let source = sc.card(A, Battlefield, NAME);
    sc.counters(source, CounterKind::PlusOne, 1);
    for _ in 0..n {
        sc.card(A, Battlefield, "Forest");
    }
    sc.cards(B, Graveyard, &[NAME, "Test Fierce Cat"]);
    sc.cards(A, Graveyard, &["Forest", "Test Great Bear"]);
    let cat = sc.card(A, Graveyard, "Test Fierce Cat");
    sc.card(A, Hand, "Test Clear Air");
    (sc, source, cat)
}
#[test]
fn exact_cost_rechecks_ownership_and_retained_ability_can_select_another_card() {
    let (mut sc, source, cat) = setup(Step::PrecombatMain, 3);
    let fox = sc.card(A, Graveyard, "Test Tiny Fox");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("mana value X")
            && text.contains("your graveyard")
            && text.contains("this ability"),
        "{text}"
    );
    s.activate(NAME);
    assert_eq!(
        s.options(),
        [
            OptionDesc::AnnounceX { value: 0 },
            OptionDesc::AnnounceX { value: 2 }
        ]
    );
    s.x(2);
    assert_eq!(
        s.options(),
        [OptionDesc::Target {
            target: Target::Object(cat)
        }]
    );
    s.target_object(cat).pay().pass_all();
    let c = chars(&s.st, source);
    assert!(c.has(Keyword::Flying));
    assert_eq!(c.power, Some(4));
    assert_eq!(c.name, "Test Fierce Cat");
    assert_eq!(s.find(A, Graveyard, "Test Fierce Cat"), Some(cat));
    s.st = harness::load_json(&harness::save_json(&s.st)).unwrap();
    s.pick(
        "copy",
        |_, o| matches!(o,OptionDesc::ActivateAbility{source:id,..} if *id==source),
    );
    assert_eq!(s.options(), [OptionDesc::AnnounceX { value: 0 }]);
    s.x(0).target_object(fox).pay().pass_all();
    assert_eq!(chars(&s.st, source).name, "Test Tiny Fox");
    assert!(chars(&s.st, source).has(Keyword::Flying));
}
#[test]
fn respect_timing_price_and_lost_target() {
    for (step, n, offer) in [
        (Step::PrecombatMain, 1, false),
        (Step::End, 2, false),
        (Step::PostcombatMain, 2, true),
    ] {
        let (sc, source, cat) = setup(step, n);
        let mut s = Script::new(sc.build());
        assert_eq!(
            s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source:id,..} if *id==source)),
            offer
        );
        if offer {
            s.activate(NAME).x(2).target_object(cat).pay();
            s.cast("Test Clear Air")
                .target_object(cat)
                .pass_all()
                .pass_all();
            assert_eq!(chars(&s.st, source).name, NAME);
        }
    }
}
#[test]
fn unbound_amount_nonpermanent_and_mixed_zone_rejected() {
    assert!(forge_test_blockers(SHAPE).is_empty());
    for bad in [
        SHAPE.replace("Count$xPaid", "Count$CardPower"),
        SHAPE.replace("Creature.YouOwn", "Instant.YouOwn"),
        SHAPE.replace("TgtZone$ Graveyard", "TgtZone$ Graveyard,Battlefield"),
        SHAPE.replace("Cost$ X", "Cost$ 2"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-641. CR 601.2, 602.2b, 707.9. Payment includes a fixed cost
// and the activating land can be tapped and then sacrificed.
const DUNE: &str = "Name:Test Hollow Dune\nManaCost:no cost\nTypes:Land Desert\n\
A:AB$ ChangeZone | Cost$ X 2 T Sac<1/Desert> | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Creature.YouOwn+cmcEQX | RememberLKI$ True | ChangeNum$ 1 | SubAbility$ Make | SorcerySpeed$ True | SpellDescription$ Text.\n\
SVar:Make:DB$ CopyPermanent | Defined$ Remembered | SetPower$ 4 | SetToughness$ 4 | SetColor$ Black | SetCreatureTypes$ Zombie | SubAbility$ Clear\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nSVar:X:Count$xPaid\nOracle:Text.";
const ZOMBIE: &str = "Name:Test Lost Figure\nManaCost:1\nTypes:Creature Zombie\nPT:1/1\nOracle:";

fn dune(lands: usize, step: Step) -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[CAT, FOX, BEAR, VANISH, DUNE, ZOMBIE], &[]),
        641,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, step);
    let dune = sc.card(A, Battlefield, "Test Hollow Dune");
    sc.cards(A, Battlefield, &vec!["Forest"; lands]);
    sc.card(B, Graveyard, "Test Lost Figure");
    sc.card(A, Graveyard, "Test Great Bear");
    sc.card(A, Graveyard, "Test Tiny Fox");
    let cat = sc.card(A, Graveyard, "Test Fierce Cat");
    sc.card(A, Hand, "Test Clear Air");
    (Script::new(sc.build()), dune, cat)
}

#[test]
fn graveyard_copy_exiles_the_target_and_sets_copiable_characteristics() {
    for remove in [false, true] {
        let (mut s, source, cat) = dune(4, Step::PrecombatMain);
        let words = rules_text(s.st.card_def(source)).join(" ");
        assert!(
            words.contains("mana value X")
                && words.contains("your graveyard")
                && words.contains("4/4")
                && words.contains("Zombie"),
            "{words}"
        );
        s.activate("Test Hollow Dune");
        assert_eq!(
            s.options(),
            [
                OptionDesc::AnnounceX { value: 0 },
                OptionDesc::AnnounceX { value: 2 }
            ]
        );
        s.x(2);
        assert_eq!(
            s.options(),
            [OptionDesc::Target {
                target: Target::Object(cat)
            }]
        );
        s.target_object(cat).pay().pick("sacrifice source", |_, o| {
            *o == OptionDesc::Card { card: source }
        });
        assert!(s.find(A, Graveyard, "Test Hollow Dune").is_some());
        if remove {
            s.cast("Test Clear Air").target_object(cat).pass_all();
        }
        let mut loaded = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
        for g in [&mut s, &mut loaded] {
            g.pass_all();
            assert!(
                g.find(A, engine_core::zones::Zone::Exile, "Test Fierce Cat")
                    .is_some()
            );
            let tokens: Vec<_> =
                g.st.zones
                    .battlefield
                    .iter()
                    .copied()
                    .filter(|&o| g.st.object(o).is_token)
                    .collect();
            assert_eq!(tokens.len(), usize::from(!remove));
            if !remove {
                let copy = chars(&g.st, tokens[0]);
                assert_eq!((copy.power, copy.toughness), (Some(4), Some(4)));
                assert!(copy.has_subtype("Zombie") && !copy.has_subtype("Cat"));
                assert_eq!(copy.colors, [card_model::Color::Black]);
                assert_eq!(copy.mana_value(), 2);
            }
        }
        assert_eq!(s.st.state_hash(), loaded.st.state_hash());
    }
}

#[test]
fn graveyard_exile_with_x_needs_fixed_mana_and_sorcery_timing() {
    for (mana, step, legal) in [
        (1, Step::PrecombatMain, false),
        (4, Step::End, false),
        (2, Step::PostcombatMain, true),
    ] {
        let (s, source, _) = dune(mana, step);
        assert_eq!(
            s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source:id,..} if *id==source)),
            legal
        );
    }
    for card in [
        DUNE.replace("YouOwn", "OppCtrl"),
        DUNE.replace("Count$xPaid", "Count$CardPower"),
        DUNE.replace("ChangeNum$ 1", "TargetMax$ 2"),
        DUNE.replace("X 2 T", "2 T"),
        DUNE.replace("RememberLKI$ True | ", ""),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}
