//! D-1005. See docs/rules-notes/d1005-web-slinging.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, mana::ManaType::Green,
    player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const ELF: &str = "Name:Test Briar Guide\nManaCost:1\nTypes:Creature Elf\nPT:1/2\n\
 A:AB$ Mana | Cost$ T | Produced$ G | SpellDescription$ Text.\nOracle:Text.";
const SAC: &str = "Name:Test Briar Guide Post\nManaCost:1\nTypes:Creature Golem\nPT:1/2\n\
 A:AB$ Mana | Cost$ T Sac<1/CARDNAME> | Produced$ G | SpellDescription$ Text.\nOracle:Text.";
const BEAR: &str = "Name:Test Briar Bear\nManaCost:0\nTypes:Creature Bear\nPT:2/2\nOracle:";
const FOX: &str = "Name:Test Briar Fox\nManaCost:3 G\nTypes:Creature Fox\nPT:2/3\nK:Web-slinging:G\nOracle:Web-slinging {G}";
const PERMIT: &str = "Name:Test Briar Permit\nManaCost:2 G\nTypes:Instant\nK:Web-slinging:G\n\
 A:SP$ Counter | TargetType$ Instant,Sorcery,Triggered | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Web-slinging {G}";
const KILL: &str = "Name:Test Briar Pruning\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Briar Loan\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Briar Stop\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[ELF, SAC, BEAR, FOX, PERMIT, KILL, TAKE, STOP], &[]),
        1005,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, "Test Briar Fox");
    sc
}
#[test]
fn a_creature_can_fund_the_spell_and_then_be_returned() {
    for use_pool in [false, true] {
        let mut sc = setup();
        let elf = sc.card(A, Battlefield, "Test Briar Guide");
        if use_pool {
            sc.card(A, Battlefield, "Forest");
        }
        let mut s = Script::new(sc.build());
        let fox = s.find(A, Hand, "Test Briar Fox").unwrap();
        let text = rules_text(s.st.card_def(fox)).join(" ");
        assert!(
            text.contains("Web-slinging {G}") && text.contains("tapped creature"),
            "{text}"
        );
        assert!(s.can_cast_with("Test Briar Fox"));
        assert!(!s.can_cast("Test Briar Fox"));
        s.cast_with("Test Briar Fox");
        if use_pool {
            s.tap("Forest", Green);
            assert_eq!(s.kind(), ChoiceKind::PayMana);
        }
        s.tap("Test Briar Guide", Green);
        assert_eq!(s.kind(), ChoiceKind::ReturnToHand);
        assert_eq!(s.options(), [OptionDesc::Card { card: elf }]);
        assert!(player_view(&s.st, B).decision.is_none());
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            g.respond(Response::Pick(vec![0]));
            assert!(g.find(A, Hand, "Test Briar Guide").is_some());
            assert_eq!(g.st.stack.len(), 1);
            assert_eq!(
                g.st.player(A).mana_pool.amounts[Green.index()],
                u32::from(use_pool)
            );
            g.pass_all();
            assert!(g.find(A, Battlefield, "Test Briar Fox").is_some());
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}
#[test]
fn a_tapped_borrowed_creature_returns_to_its_owner_even_if_the_spell_is_countered() {
    let mut sc = setup();
    let bear = sc.card(B, Battlefield, "Test Briar Bear");
    sc.tapped(bear);
    sc.card(A, Hand, "Test Briar Loan");
    sc.card(B, Hand, "Test Briar Stop");
    sc.card(A, Battlefield, "Forest");
    sc.card(A, Battlefield, "Test Briar Bear");
    let mut s = Script::new(sc.build());
    assert!(!s.can_cast_with("Test Briar Fox"));
    s.cast("Test Briar Loan").target_object(bear).pass_all();
    s.cast_with("Test Briar Fox").pay();
    assert_eq!(s.options(), [OptionDesc::Card { card: bear }]);
    s.respond(Response::Pick(vec![0]));
    assert!(s.find(B, Hand, "Test Briar Bear").is_some());
    s.pass()
        .cast("Test Briar Stop")
        .target("Test Briar Fox")
        .pass_all();
    assert!(s.find(A, Graveyard, "Test Briar Fox").is_some());
    assert!(s.find(B, Hand, "Test Briar Bear").is_some());
}
#[test]
fn choosing_a_spell_target_precedes_returning_a_tapped_creature_as_cost() {
    let mut sc = setup();
    let bear = sc.card(A, Battlefield, "Test Briar Bear");
    sc.sick(bear);
    sc.tapped(bear);
    sc.card(A, Hand, "Test Briar Permit");
    sc.card(B, Hand, "Test Briar Pruning");
    sc.card(A, Battlefield, "Forest");
    let mut s = Script::new(sc.build());
    assert!(!s.can_cast_with("Test Briar Permit"));
    s.pass()
        .cast("Test Briar Pruning")
        .target_object(bear)
        .pass();
    let spell = s.st.stack[0].id;
    s.cast_with("Test Briar Permit").target_object(spell).pay();
    assert_eq!(s.options(), [OptionDesc::Card { card: bear }]);
    s.respond(Response::Pick(vec![0])).pass_all();
    assert!(s.find(A, Hand, "Test Briar Bear").is_some());
    assert_eq!(
        s.count(|e| matches!(e,Event::Countered{object} if *object==spell)),
        1
    );
}
#[test]
fn a_sacrificed_or_untappable_mana_creature_cannot_complete_both_payments() {
    for name in [
        "Test Briar Guide",
        "Test Briar Guide Post",
        "Test Briar Bear",
    ] {
        let mut sc = setup();
        sc.card(A, Battlefield, "Forest");
        let creature = sc.card(A, Battlefield, name);
        if name == "Test Briar Guide" {
            sc.sick(creature);
        }
        let s = Script::new(sc.build());
        assert!(!s.can_cast_with("Test Briar Fox"), "{name}");
    }
}
#[test]
fn paying_the_normal_price_never_returns_a_creature() {
    let mut sc = setup();
    let bear = sc.card(A, Battlefield, "Test Briar Bear");
    sc.tapped(bear);
    sc.cards(A, Battlefield, &["Forest"; 4]);
    let mut s = Script::new(sc.build());
    assert!(s.can_cast_with("Test Briar Fox"));
    s.cast("Test Briar Fox").pay().pass_all();
    assert!(s.st.object(bear).tapped);
    assert!(s.find(A, Battlefield, "Test Briar Fox").is_some());
}
#[test]
fn parameterized_and_other_payment_shapes_remain_blocked() {
    for cost in ["X", "no cost", "G:Card.Legendary", "Return<1/Creature>"] {
        assert!(
            !forge_test_blockers(&FOX.replace("Web-slinging:G", &format!("Web-slinging:{cost}")))
                .is_empty()
        );
    }
}

// D-2732. Snapshot the returned creature at the point of payment.
const SPIDER:&str="Name:Test Briar Spider
ManaCost:3 G
Types:Creature Spider
PT:2/2
K:Web-slinging:G
R:Event$ Moved | ValidCard$ Card.Self+webSlinged+wasCast | Destination$ Battlefield | ReplacementResult$ Updated | ReplaceWith$ Gain | Description$ Text.
SVar:Gain:DB$ PutCounter | ETB$ True | Defined$ Self | CounterType$ P1P1 | CounterNum$ Charge
SVar:Charge:CastSA>Returned$CardManaCost
Oracle:Web-slinging {G}\\nText.";
const ECHO: &str = "Name:Test Briar Mirror\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Creature.YouCtrl | TargetType$ Spell | SpellDescription$ Text.\nOracle:Copy target creature spell you control.";
const TWICE: &str = "Name:Test Briar Growth\nManaCost:1\nTypes:Enchantment\nR:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ More | Description$ Text.\nSVar:More:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ X\nSVar:X:ReplaceCount$CounterNum/Twice\nOracle:Text.";
const SILK: &str = "Test Briar Spider";
fn counter_scene() -> Scenario {
    assert_eq!(forge_test_blockers(SPIDER), Vec::<String>::new());
    let guide = ELF.replace("ManaCost:1", "ManaCost:X 2 G");
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[SPIDER, &guide, BEAR, TWICE, ECHO], &[]),
        2732,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, SILK);
    sc
}
#[test]
fn preserve_the_value_through_saves_cost_payment_and_a_counter_replacement() {
    for token in [false, true] {
        let mut sc = counter_scene();
        let id = sc.card(A, Battlefield, "Test Briar Guide");
        if token {
            sc.st.objects.get_mut(&id).unwrap().is_token = true;
        }
        sc.card(A, Battlefield, "Test Briar Growth");
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(s.find(A, Hand, SILK).unwrap())).join(" ");
        assert!(
            words.contains("mana value") && words.contains("Web-slinging"),
            "{words}"
        );
        s.cast_with(SILK).tap("Test Briar Guide", Green);
        assert_eq!(s.kind(), ChoiceKind::ReturnToHand);
        let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
        s.respond(Response::Pick(vec![0]));
        assert_eq!(s.st.stack[0].returned_mana_value, Some(3));
        assert_eq!(s.find(A, Hand, "Test Briar Guide").is_none(), token);
        let hash = s.st.state_hash();
        let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
        assert_eq!(s.st.state_hash(), hash);
        s.pass_all();
        let spider = s.find(A, Battlefield, SILK).unwrap();
        assert_eq!(
            s.st.object(spider)
                .counters_of(card_model::CounterKind::PlusOne),
            6
        );
    }
}
#[test]
fn a_copy_retains_the_web_slinging_decision_but_was_never_cast() {
    let mut sc = counter_scene();
    sc.card(A, Battlefield, "Test Briar Guide");
    sc.card(A, Hand, "Test Briar Mirror");
    let mut s = Script::new(sc.build());
    s.cast_with(SILK)
        .tap("Test Briar Guide", Green)
        .respond(Response::Pick(vec![0]));
    s.cast("Test Briar Mirror").target(SILK).pay().pass_all();
    assert_eq!(s.st.stack.len(), 2);
    assert!(s.st.stack[0].alt.is_some());
    assert_eq!(s.st.stack[0].alt, s.st.stack[1].alt);
    assert_eq!(s.st.stack[1].returned_mana_value, Some(3));
    s.pass_all();
    let token = s.find(A, Battlefield, SILK).unwrap();
    assert!(s.st.object(token).is_token);
    assert_eq!(
        s.st.object(token)
            .counters_of(card_model::CounterKind::PlusOne),
        0
    );
    s.pass_all();
    let original =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .find(|&id| s.name(id) == SILK && !s.st.object(id).is_token)
            .unwrap();
    assert_eq!(
        s.st.object(original)
            .counters_of(card_model::CounterKind::PlusOne),
        3
    );
}
#[test]
fn normal_price_and_a_zero_value_return_both_enter_without_counters() {
    for normal in [false, true] {
        let mut sc = counter_scene();
        sc.cards(A, Battlefield, &["Forest"; 4]);
        let bear = sc.card(A, Battlefield, "Test Briar Bear");
        sc.st.objects.get_mut(&bear).unwrap().tapped = true;
        let mut s = Script::new(sc.build());
        if normal {
            s.cast(SILK).pay();
        } else {
            s.cast_with(SILK).pay().respond(Response::Pick(vec![0]));
        }
        assert_eq!(s.st.stack[0].returned_mana_value, (!normal).then_some(0));
        s.pass_all();
        let spider = s.find(A, Battlefield, SILK).unwrap();
        assert_eq!(
            s.st.object(spider)
                .counters_of(card_model::CounterKind::PlusOne),
            0
        );
        assert_eq!(s.find(A, Battlefield, "Test Briar Bear").is_some(), normal);
    }
}
#[test]
fn require_an_actual_web_slinging_price_and_the_matching_entry_condition() {
    for (from, to) in [
        ("K:Web-slinging:G\n", ""),
        ("Card.Self+webSlinged+wasCast", "Card.Self+webSlinged"),
        ("ETB$ True", "ETB$ False"),
        ("Returned$CardManaCost", "Returned$CardPower"),
        ("CounterType$ P1P1", "CounterType$ SHIELD"),
        ("Defined$ Self", "Defined$ Remembered"),
    ] {
        assert!(
            !forge_test_blockers(&SPIDER.replace(from, to)).is_empty(),
            "{from}"
        );
    }
}
