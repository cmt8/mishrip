//! D-288. Invented cards. See docs/rules-notes/d288-cast-mana.md.
use card_model::{CardDefId, CounterKind};
use engine_core::actions::{GameAction, execute};
use engine_core::mana::ManaType::{Blue, Colorless, Green, Red};
use engine_core::testing::Scenario;
use engine_core::zones::Zone::{Battlefield, Graveyard, Hand};
use engine_core::{GameConfig, OptionDesc, PlayerId, Response, player_view};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SPELL: &str = "Name:Test Lantern Song\nManaCost:3 U\nTypes:Instant\n\
    A:SP$ GainLife | LifeAmount$ Y | SpellDescription$ Text.\nSVar:Y:Count$Converge\nOracle:Text.";
const SCOUT: &str = "Name:Test Lantern Scout\nManaCost:2 U\nTypes:Creature Scout\nPT:1/1\n\
    K:etbCounter:P1P1:Y:no Condition:Text.\n\
    T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Any | Destination$ Battlefield | Execute$ Glow | TriggerDescription$ Text.\n\
    SVar:Glow:DB$ GainLife | LifeAmount$ X\nSVar:X:Count$Converge\nSVar:Y:SVar$X/Twice\nOracle:Text.";
const MIRROR: &str = "Name:Test Lantern Mirror\nManaCost:0\nTypes:Instant\n\
    A:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Lantern Snuff\nManaCost:0\nTypes:Instant\n\
    A:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const LAMP: &str = "Name:Test Lantern Stand\nManaCost:0\nTypes:Artifact\n\
    A:AB$ Mana | Cost$ T | Produced$ C | SpellDescription$ Text.\nOracle:Text.";
const MORPH: &str =
    "Name:Test Lantern Shade\nManaCost:5 B\nTypes:Creature Shade\nPT:4/2\nK:Morph:B\nOracle:Text.";

fn setup(extra: &[&str]) -> Scenario {
    let mut cards = vec![SCOUT, KILL, MIRROR, LAMP, MORPH];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&cards, &[]),
        288,
    );
    for seat in [A, B] {
        sc.library(seat, "Forest", 20);
    }
    sc
}

#[test]
fn cr_106_1a_distinct_colors_generic_spending_and_colorless() {
    let mut sc = setup(&[SPELL]);
    sc.cards(
        A,
        Battlefield,
        &["Island", "Island", "Mountain", "Test Lantern Stand"],
    );
    sc.card(A, Hand, "Test Lantern Song");
    let mut s = Script::new(sc.build());
    s.cast("Test Lantern Song")
        .tap("Island", Blue)
        .tap("Island", Blue)
        .tap("Mountain", Red)
        .tap("Test Lantern Stand", Colorless);
    let stack = player_view(&s.st, B).stack;
    let payment = stack[0].spent_to_cast;
    assert_eq!(payment.total(), 4);
    assert_eq!(payment.colors(), 2);
    assert_eq!(payment.amounts[Blue.index()], 2);
    assert_eq!(payment.amounts[Colorless.index()], 1);
    let hash = s.st.state_hash();
    s.st = load_json(&save_json(&s.st)).unwrap();
    assert_eq!(s.st.state_hash(), hash);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 42);
    let yard = s.find(A, Graveyard, "Test Lantern Song").unwrap();
    assert!(s.st.object(yard).spent_to_cast.is_empty());
}

#[test]
fn cr_400_7d_etb_counters_and_trigger_retain_cast_colors_through_lki() {
    let mut sc = setup(&[]);
    sc.cards(A, Battlefield, &["Island", "Forest", "Mountain"]);
    sc.cards(A, Hand, &["Test Lantern Scout", "Test Lantern Snuff"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Lantern Scout").pay().pass_all();
    let id = s.find(A, Battlefield, "Test Lantern Scout").unwrap();
    assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 6);
    assert_eq!(s.st.object(id).spent_to_cast.colors(), 3);
    s.cast("Test Lantern Snuff")
        .target_object(id)
        .pay()
        .pass_all();
    assert!(s.find(A, Graveyard, "Test Lantern Scout").is_some());
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pass_all();
    assert_eq!(s.st.player(A).life, 43);
}

#[test]
fn cr_707_10_copied_spell_keeps_x_and_spent_no_mana() {
    let x = SPELL.replace("ManaCost:3 U", "ManaCost:X U");
    let mut sc = setup(&[&x]);
    sc.cards(A, Battlefield, &["Island", "Forest", "Mountain"]);
    sc.cards(A, Hand, &["Test Lantern Song", "Test Lantern Mirror"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Lantern Song")
        .respond(Response::Number(2))
        .pay();
    let original = s.st.stack[0].id;
    s.cast("Test Lantern Mirror")
        .target_object(original)
        .pay()
        .pass_all();
    let stack = player_view(&s.st, B).stack;
    assert_eq!(stack.len(), 2);
    assert!(stack.iter().all(|s| s.x == 2));
    assert_eq!(
        stack
            .iter()
            .find(|s| s.id == original)
            .unwrap()
            .spent_to_cast
            .colors(),
        3
    );
    assert!(
        stack
            .iter()
            .find(|s| s.id != original)
            .unwrap()
            .spent_to_cast
            .is_empty()
    );
    s.pass_all();
    assert_eq!(s.st.player(A).life, 40);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 43);
}

#[test]
fn cr_601_2h_cost_reductions_and_convoke_spend_no_mana() {
    let reducer = "Name:Test Lantern Ledger\nManaCost:1\nTypes:Artifact\n\
        S:Mode$ ReduceCost | Type$ Spell | ValidCard$ Instant | Activator$ You | Amount$ 2\nOracle:Text.";
    let gift = SPELL.replace("Types:Instant", "Types:Instant\nK:Convoke");
    let mut sc = setup(&[reducer, &gift]);
    sc.cards(A, Battlefield, &["Forest", "Test Lantern Ledger"]);
    let creature = sc.card(A, Battlefield, "Test Lantern Scout");
    sc.card(A, Hand, "Test Lantern Song");
    let mut s = Script::new(sc.build());
    s.cast("Test Lantern Song");
    assert!(!s.has(|_, o| matches!(o, OptionDesc::TapToPay { .. })));
    s.tap("Forest", Green).pick(
        "convoke",
        |_, o| matches!(o,OptionDesc::TapToPay{source,mana:Some(Blue)} if *source==creature),
    );
    let paid = player_view(&s.st, A).stack[0].spent_to_cast;
    assert_eq!(paid.total(), 1);
    assert_eq!(paid.amounts[Green.index()], 1);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 41);
}

#[test]
fn cr_708_and_702_26_only_the_payment_is_public_on_a_face_down_card() {
    let mut sc = setup(&[]);
    sc.cards(A, Battlefield, &["Mountain", "Island", "Forest"]);
    let card = sc.card(A, Hand, "Test Lantern Shade");
    let mut s = Script::new(sc.build());
    // Older saves lack the field. Empty histories still serialize that way.
    let old = save_json(&s.st);
    assert!(!old.contains("spent_to_cast"));
    s.st = load_json(&old).unwrap();
    s.pick(
        "face down",
        |_, o| matches!(o,OptionDesc::CastFaceDown{card:id,..} if *id==card),
    )
    .pay();
    let spell = &player_view(&s.st, B).stack[0];
    assert_eq!(spell.card, CardDefId::FACE_DOWN);
    assert_eq!(spell.spent_to_cast.colors(), 3);
    s.pass_all();
    let id =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .find(|&id| s.st.object(id).face_down.is_some())
            .unwrap();
    execute(&mut s.st, GameAction::PhaseOut { objects: vec![id] });
    let phased = &player_view(&s.st, B).phased_out[0];
    assert_eq!(phased.card, CardDefId::FACE_DOWN);
    assert!(phased.underneath.is_none());
    assert_eq!(phased.spent_to_cast.colors(), 3);
    execute(&mut s.st, GameAction::PhaseIn { objects: vec![id] });
    let public = player_view(&s.st, B);
    let visible = public.battlefield.iter().find(|o| o.id == id).unwrap();
    assert_eq!(visible.card, CardDefId::FACE_DOWN);
    assert!(visible.underneath.is_none());
    assert_eq!(visible.spent_to_cast.colors(), 3);
}

#[test]
fn unsupported_converge_expressions_fail_closed() {
    for kw in ["Converge Snow", "ConvergeX", "Converge/Unsupported"] {
        assert!(!forge_test_blockers(&SPELL.replace("Converge", kw)).is_empty());
    }
}

#[test]
fn cr_106_6_restricted_mana_counts_but_a_filter_payment_does_not() {
    let lens = "Name:Test Lantern Lens\nManaCost:0\nTypes:Artifact\n\
        A:AB$ Mana | Cost$ G | Produced$ U | SpellDescription$ Text.\nOracle:Text.";
    let land = "Name:Test Lantern Bank\nManaCost:no cost\nTypes:Land\n\
        A:AB$ Mana | Cost$ T | Produced$ R | RestrictValid$ Spell.Creature | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = setup(&[lens, land]);
    sc.cards(
        A,
        Battlefield,
        &["Forest", "Island", "Test Lantern Lens", "Test Lantern Bank"],
    );
    sc.card(A, Hand, "Test Lantern Scout");
    let mut s = Script::new(sc.build());
    s.cast("Test Lantern Scout")
        .tap("Forest", Green)
        .tap("Test Lantern Lens", Blue)
        .tap("Island", Blue)
        .tap("Test Lantern Bank", Red);
    let payment = player_view(&s.st, B).stack[0].spent_to_cast;
    assert_eq!(payment.total(), 3);
    assert_eq!(payment.colors(), 2);
    assert_eq!(payment.amounts[Green.index()], 0);
    assert_eq!(payment.amounts[Blue.index()], 2);
    assert_eq!(payment.amounts[Red.index()], 1);
}

// D-1481. The comparison is a resolving condition, not a target filter.
const RAY: &str = "Name:Test Lantern Cut\nManaCost:X U\nTypes:Sorcery\n\
A:SP$ ChangeZone | ValidTgts$ Permanent.nonLand | Origin$ Battlefield | Destination$ Exile | ConditionDefined$ Targeted | ConditionPresent$ Permanent.nonLand+cmcLEY | ConditionCompare$ EQ1 | SpellDescription$ Text.\n\
SVar:X:Count$xPaid\nSVar:Y:Count$Converge\nOracle:Text.";
const LOCK: &str = "Name:Test Lantern Lock\nManaCost:2\nTypes:Artifact\nOracle:";

#[test]
fn legal_nonland_target_can_exceed_the_number_of_colors_spent() {
    for (second, works) in [
        ("Island", false),
        ("Mountain", true),
        ("Test Lantern Stand", false),
    ] {
        let mut sc = setup(&[RAY, LOCK]);
        let lands = sc.cards(A, Battlefield, &["Island", second]);
        let target = sc.card(B, Battlefield, "Test Lantern Lock");
        let source = sc.card(A, Hand, "Test Lantern Cut");
        let mut s = Script::new(sc.build());
        let text = card_model::describe::rules_text(s.st.card_def(source)).join(" ");
        assert!(
            text.contains("nonland permanent") && text.contains("number of colors of mana spent"),
            "{text}"
        );
        s.cast("Test Lantern Cut").x(1);
        assert!(!s.has(|_,o|matches!(o,OptionDesc::Target{target:engine_core::stack::Target::Object(object)} if *object==lands[0])));
        s.target_object(target).pay();
        assert_eq!(
            player_view(&s.st, B).stack[0].spent_to_cast.colors(),
            if works { 2 } else { 1 }
        );
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.pass_all();
        assert_eq!(
            s.find(B, engine_core::zones::Zone::Exile, "Test Lantern Lock")
                .is_some(),
            works
        );
        assert_eq!(s.st.objects.contains_key(&target), !works);
        assert!(s.st.stack.is_empty());
    }
}

#[test]
fn copy_inherits_x_but_uses_its_own_payment_for_the_nonland_check() {
    let mut sc = setup(&[RAY, LOCK]);
    sc.cards(A, Battlefield, &["Island", "Mountain"]);
    sc.cards(A, Hand, &["Test Lantern Cut", "Test Lantern Mirror"]);
    let target = sc.card(B, Battlefield, "Test Lantern Lock");
    let mut s = Script::new(sc.build());
    s.cast("Test Lantern Cut").x(1).target_object(target).pay();
    let orig = s.st.stack[0].id;
    s.cast("Test Lantern Mirror")
        .target_object(orig)
        .pay()
        .pass_all();
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all();
    assert!(s.st.objects.contains_key(&target));
    s.pass_all();
    assert!(
        s.find(B, engine_core::zones::Zone::Exile, "Test Lantern Lock")
            .is_some()
    );
}

#[test]
fn unrelated_or_stricter_target_filters_must_not_be_dropped() {
    for bad in [
        RAY.replace("ValidTgts$ Permanent.nonLand", "ValidTgts$ Permanent"),
        RAY.replace("nonLand+cmcLEY", "nonLand+Blue+cmcLEY"),
        RAY.replace("nonLand+cmcLEY", "nonLand+cmcGEY"),
        RAY.replace("ConditionCompare$ EQ1", "ConditionCompare$ EQ0"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
