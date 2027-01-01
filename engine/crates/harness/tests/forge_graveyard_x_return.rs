//! D-1241. See docs/rules-notes/d1241-graveyard-x-return.md.
use card_model::{CounterKind, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    layers::chars,
    stack::Target,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Exile, Graveyard, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Chronicle Key";
const KEY: &str = r#"Name:Test Chronicle Key
ManaCost:2
Types:Artifact
A:AB$ ChangeZone | PrecostDesc$ Wake — | Cost$ X T | Origin$ Graveyard | ValidTgts$ Saga.YouOwn+cmcEQX | Destination$ Battlefield | WithCountersType$ FINALITY | WithCountersAmount$ 1 | RememberChanged$ True | SorcerySpeed$ True | SubAbility$ Dash | SpellDescription$ Text.
SVar:Dash:DB$ Pump | Defined$ Remembered | KW$ Haste | SubAbility$ Forget
SVar:Forget:DB$ Cleanup | ClearRemembered$ True
SVar:X:Count$xPaid
Oracle:Text."#;
const DUST: &str = "Name:Test Chronicle Dust\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Chronicle Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/1\nOracle:";
const ZERO: &str = "Test First Chapter";
const TWO: &str = "Test Later Chapter";
const BIG: &str = "Test Lost Chapter";
fn scene(step: Step, mana: usize) -> (Scenario, ObjectId, ObjectId) {
    let saga = |name, mana| {
        format!(
            "Name:{name}\nManaCost:{mana}\nTypes:Enchantment Creature Saga Bird\nPT:2/2\nK:Chapter:2:Read,Read\nSVar:Read:DB$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text."
        )
    };
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                KEY,
                DUST,
                FOX,
                &saga(ZERO, "X"),
                &saga(TWO, "2"),
                &saga(BIG, "4"),
            ],
            &[],
        ),
        1241,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, step);
    let key = sc.card(A, Battlefield, NAME);
    sc.cards(A, Battlefield, &vec!["Forest"; mana]);
    sc.cards(A, Graveyard, &[BIG, "Test Chronicle Fox"]);
    let two = sc.card(A, Graveyard, TWO);
    sc.cards(B, Graveyard, &[ZERO, TWO]);
    sc.card(A, Hand, "Test Chronicle Dust");
    (sc, key, two)
}

fn drive_to(s: &mut Script, p: PlayerId) {
    for _ in 0..120 {
        if s.kind() == ChoiceKind::Priority {
            if s.st.turn.active == p
                && s.st.turn.step == Step::PrecombatMain
                && s.st.stack.is_empty()
            {
                return;
            }
            s.pass();
            continue;
        }
        let r = match &s.decision().prim {
            Primitive::PickN { min, .. } => Response::Pick((0..*min).collect()),
            Primitive::PickNumber { min, .. } => Response::Number(*min),
            Primitive::Allocate { per_min, .. } => Response::Allocate(per_min.clone()),
            Primitive::Order => Response::Order((0..s.options().len()).collect()),
        };
        s.respond(r);
    }
    panic!("next main phase not reached");
}

#[test]
fn pay_exactly_for_a_saga_apply_entry_counters_then_grant_haste() {
    let (mut sc, key, two) = scene(Step::PrecombatMain, 3);
    sc.card(A, Graveyard, ZERO);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(key)).join(" ");
    assert!(
        text.contains("mana value X")
            && text.contains("Saga")
            && text.contains("haste")
            && text.contains("finality"),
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
            target: Target::Object(two)
        }]
    );
    s.target_object(two).pay();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut saved] {
        game.pass_all();
        let new = game.find(A, Battlefield, TWO).unwrap();
        assert!(game.st.object(key).tapped);
        assert_eq!(game.st.object(new).counters_of(CounterKind::FINALITY), 1);
        assert_eq!(game.st.object(new).counters_of(CounterKind::LORE), 1);
        assert!(chars(&game.st, new).has(Keyword::Haste));
        assert_eq!(game.st.stack.len(), 1);
        game.pass_all();
        assert_eq!(game.st.player(A).life, 41);
        drive_to(game, B);
        assert!(!chars(&game.st, new).has(Keyword::Haste));
        drive_to(game, A);
        assert!(game.find(A, Exile, TWO).is_some());
        assert_eq!(game.st.player(A).life, 42);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn timing_and_payment_restrict_the_activation() {
    for (step, mana) in [(Step::Upkeep, 4), (Step::PrecombatMain, 1)] {
        let (sc, key, _) = scene(step, mana);
        let s = Script::new(sc.build());
        assert!(!s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==key)));
    }
}
#[test]
fn moving_the_target_in_response_does_not_refund_the_cost() {
    let (sc, key, two) = scene(Step::PrecombatMain, 2);
    let mut s = Script::new(sc.build());
    s.activate(NAME).x(2).target_object(two).pay();
    s.cast("Test Chronicle Dust")
        .target_object(two)
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.st.object(key).tapped);
    assert!(s.find(A, Exile, TWO).is_some());
    assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 1);
}
#[test]
fn require_one_target_and_announced_x() {
    for bad in [
        KEY.replace("X T", "2 T"),
        KEY.replace("Count$xPaid", "Count$CardManaCost"),
        KEY.replace("YouOwn", "OppOwn"),
        KEY.replace("ValidTgts$", "TargetMax$ 2 | ValidTgts$"),
        KEY.replace("RememberChanged$ True | ", ""),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn a_variable_loyalty_price_must_cover_the_target_even_before_activation() {
    let caller = "Name:Test Copper Poet\nManaCost:4\nTypes:Legendary Planeswalker Ajani\nLoyalty:3\n\
A:AB$ ChangeZone | Cost$ SubCounter<X/LOYALTY> | Planeswalker$ True | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Creature.YouOwn+cmcEQX | StaticEffect$ Change | SpellDescription$ Text.\n\
SVar:Change:Mode$ Continuous | Affected$ Card.IsRemembered | AddType$ Elf\nSVar:X:Count$xPaid\nOracle:Text.";
    let giant = "Name:Test Copper Giant\nManaCost:3\nTypes:Creature Giant\nPT:3/3\nOracle:";
    for n in [2, 3] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[caller, giant], &[]),
            1241,
        );
        sc.turn(A, Step::PrecombatMain);
        let source = sc.card(A, Battlefield, "Test Copper Poet");
        sc.counters(source, CounterKind::LOYALTY, n);
        let target = sc.card(A, Graveyard, "Test Copper Giant");
        let mut s = Script::new(sc.build());
        assert_eq!(
            s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source:id,..} if *id==source)),
            n == 3
        );
        if n == 3 {
            s.activate("Test Copper Poet")
                .x(3)
                .target_object(target)
                .pay()
                .pass_all();
            let id = s.find(A, Battlefield, "Test Copper Giant").unwrap();
            assert!(chars(&s.st, id).has_subtype("Elf"));
            assert!(s.find(A, Graveyard, "Test Copper Poet").is_some());
        }
    }
}
#[test]
fn an_exile_price_can_select_a_creature_from_any_graveyard() {
    let machine = "Name:Test Leaf Loom\nManaCost:1\nTypes:Artifact\n\
A:AB$ ChangeZone | Cost$ X T | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Creature.cmcEQX | SubAbility$ Make | SorcerySpeed$ True | SpellDescription$ Text.\n\
SVar:Make:DB$ Token | TokenScript$ test_leaf | RememberTokens$ True | SubAbility$ Mark\n\
SVar:Mark:DB$ PutCounter | Defined$ Remembered | CounterType$ P1P1 | CounterNum$ X | SubAbility$ Forget\n\
SVar:Forget:DB$ Cleanup | ClearRemembered$ True\nSVar:X:Count$xPaid\nOracle:Text.";
    let token = (
        "test_leaf",
        "Name:Test Leafling\nManaCost:no cost\nTypes:Creature Plant\nColors:green\nPT:0/0\nOracle:",
    );
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[machine, FOX], &[token]),
        1241,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, &["Test Leaf Loom", "Forest"]);
    let target = sc.card(B, Graveyard, "Test Chronicle Fox");
    let mut s = Script::new(sc.build());
    s.activate("Test Leaf Loom")
        .x(1)
        .target_object(target)
        .pay()
        .pass_all();
    assert!(s.find(B, Exile, "Test Chronicle Fox").is_some());
    let id = s.find(A, Battlefield, "Test Leafling").unwrap();
    assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 1);
}
