//! D-1477. Only a cast with a positive payment count triggers replicate.
use card_model::{OptionalCostKind::Replicate, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId, Primitive, Response, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const RAIN: &str = "Name:Test Forked Rain\nManaCost:U\nTypes:Instant\nK:Replicate:1 U\nA:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nOracle:Replicate {1}{U} (Text.)\\nText.";
const ECHO: &str = "Name:Test Echo Gift\nManaCost:U\nTypes:Instant\nK:Replicate:1\nA:SP$ GainLife | ValidTgts$ Player | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Replicate {1}\\nText.";
const DENY: &str = "Name:Test Quiet Tide\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const ANCHOR: &str = "Name:Test Anchor Rope\nManaCost:U\nTypes:Enchantment Aura\nK:Enchant:Creature\nK:Replicate:1\nS:Mode$ Continuous | Affected$ Creature.EnchantedBy | AddPower$ 1 | Description$ Text.\nOracle:Enchant creature\\nReplicate {1}\\nText.";
const FISH: &str = "Name:Test Dart Fish\nManaCost:U\nTypes:Creature Fish\nPT:1/1\nOracle:";

fn setup(lands: usize, extra: &[&str]) -> Scenario {
    let mut spells = vec![RAIN, ECHO, DENY];
    spells.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&spells, &[]),
        1477,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    for _ in 0..lands {
        sc.card(A, Battlefield, "Island");
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}

fn choose(s: &mut Script, n: u32, max: u32) {
    assert_eq!(s.kind(), ChoiceKind::PayOptionalCost(Replicate(0)));
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max });
    s.st = load_json(&save_json(&s.st)).unwrap();
    let hash = s.st.state_hash();
    assert!(engine_core::step(&mut s.st, Response::Number(max + 1)).is_err());
    assert_eq!(s.st.state_hash(), hash);
    s.respond(Response::Number(n));
}

#[test]
fn only_paid_repetitions_copy_and_the_copies_are_not_cast() {
    for (lands, n) in [(1, 0), (5, 0), (5, 1), (5, 2)] {
        let mut sc = setup(lands, &[]);
        let id = sc.card(A, Hand, "Test Forked Rain");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            text.contains("Replicate {1}{U}")
                && text.contains("each time you paid that cost")
                && !text.contains("other spell"),
            "{text}"
        );
        s.cast("Test Forked Rain");
        if lands > 1 {
            choose(&mut s, n, 2);
        }
        s.pay();
        let view = player_view(&s.st, B);
        assert_eq!(view.stack[0].optional, (n > 0).then_some(Replicate(n)));
        assert_eq!(
            harness::text::board(&view).contains("replicate paid"),
            n > 0
        );
        assert_eq!(
            s.st.object(s.st.stack[0].id).spent_to_cast.total(),
            1 + 2 * n
        );
        assert_eq!(s.st.stack.len(), 1 + usize::from(n > 0));
        if n > 0 {
            s.pass_all();
        }
        assert_eq!(s.st.stack.len(), 1 + n as usize);
        for _ in 0..=n {
            s.pass_all();
        }
        assert_eq!(s.count(|e| matches!(e, Event::SpellCast { .. })), 1);
        assert_eq!(
            s.count(|e| matches!(e, Event::CopiedOnStack { .. })),
            n as usize
        );
        assert_eq!(s.st.zones.list(Hand, A).len(), 1 + n as usize);
        assert!(s.st.stack.is_empty());
    }
}

#[test]
fn copied_targets_can_be_changed_independently_after_saving() {
    let mut sc = setup(3, &[]);
    sc.card(A, Hand, "Test Echo Gift");
    let mut s = Script::new(sc.build());
    s.cast("Test Echo Gift");
    choose(&mut s, 2, 2);
    s.target_player(A).pay().pass_all().target_player(B);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.target_player(A);
        assert_eq!(g.st.stack.len(), 3);
        g.pass_all().pass_all().pass_all();
        assert_eq!([A, B].map(|p| g.st.player(p).life), [24, 22]);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn countering_original_leaves_copies_with_linked_count_and_x() {
    let variable = RAIN
        .replace("ManaCost:U", "ManaCost:X U")
        .replace("NumCards$ 1", "NumCards$ X")
        .replace("Oracle:", "SVar:X:Count$xPaid\nOracle:");
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[&variable, DENY], &[]),
        1477,
    );
    for p in [A, B] {
        sc.library(p, "Island", 12);
    }
    sc.cards(A, Battlefield, &["Island"; 7]);
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, "Test Forked Rain");
    sc.card(B, Hand, "Test Quiet Tide");
    let mut s = Script::new(sc.build());
    s.cast("Test Forked Rain");
    choose(&mut s, 2, 3);
    s.x(2).pay();
    let id = s.st.stack[0].id;
    s.pass()
        .cast("Test Quiet Tide")
        .target_object(id)
        .pay()
        .pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pass_all();
    assert_eq!(s.st.stack.len(), 2);
    for so in &s.st.stack {
        assert_eq!(so.x, 2);
        assert_eq!(so.optional, Some(Replicate(2)));
    }
    s.pass_all().pass_all();
    assert_eq!(s.st.zones.list(Hand, A).len(), 4);
}

#[test]
fn a_replicated_aura_becomes_an_attached_token() {
    let mut sc = setup(2, &[ANCHOR, FISH]);
    let p = sc.card(A, Battlefield, "Test Dart Fish");
    let q = sc.card(B, Battlefield, "Test Dart Fish");
    sc.card(A, Hand, "Test Anchor Rope");
    let mut s = Script::new(sc.build());
    s.cast("Test Anchor Rope");
    choose(&mut s, 1, 1);
    s.target_object(p)
        .pay()
        .pass_all()
        .target_object(q)
        .pass_all()
        .pass_all();
    let mut attached: Vec<_> =
        s.st.zones
            .battlefield
            .iter()
            .filter(|&&id| s.name(id) == "Test Anchor Rope")
            .map(|&id| {
                let o = s.st.object(id);
                (o.is_token, o.attached_to)
            })
            .collect();
    attached.sort();
    assert_eq!(attached, [(false, Some(p)), (true, Some(q))]);
}

#[test]
fn ambiguous_mismatched_or_unbounded_prices_stay_blocked() {
    for bad in [
        "X",
        "0",
        "PayEnergy<3>",
        "1 U\nK:Replicate:1 U",
        "1 U\nK:Kicker:1",
    ] {
        assert!(
            !forge_test_blockers(&RAIN.replace("Replicate:1 U", &format!("Replicate:{bad}")))
                .is_empty(),
            "{bad}"
        );
    }
    assert!(!forge_test_blockers(&RAIN.replace("{1}{U}", "{U}")).is_empty());
}

#[test]
fn a_copied_replicate_trigger_uses_the_original_payment_count() {
    const LENS: &str = "Name:Test Estuary Lens\nManaCost:1\nTypes:Artifact\nA:AB$ CopySpellAbility | Cost$ T | TargetType$ Triggered.YouCtrl | ValidTgts$ Card,Emblem | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target triggered ability you control. You may choose new targets for the copy.";
    let mut sc = setup(5, &[LENS]);
    sc.card(A, Hand, "Test Forked Rain");
    sc.card(A, Battlefield, "Test Estuary Lens");
    let mut s = Script::new(sc.build());
    s.cast("Test Forked Rain");
    choose(&mut s, 2, 2);
    s.pay();
    let trigger = s.st.stack[1].id;
    s.activate("Test Estuary Lens")
        .target_object(trigger)
        .pay()
        .pass_all();
    assert_eq!(s.st.stack.len(), 3);
    for left in [4, 3, 2, 3, 2, 1, 0] {
        s.pass_all();
        assert_eq!(s.st.stack.len(), left);
    }
    assert_eq!(s.st.zones.list(Hand, A).len(), 5);
    assert_eq!(s.count(|e| matches!(e, Event::SpellCast { .. })), 1);
}

#[test]
fn one_copy_counters_a_colorless_spell_while_the_other_counters_a_trigger() {
    const BELL: &str = "Name:Test Reef Bell\nManaCost:0\nTypes:Artifact\nK:Flash\nT:Mode$ SpellCast | ValidCard$ Card.Self | ValidActivatingPlayer$ You | TriggerZones$ Stack | Execute$ Ring | TriggerDescription$ Text.\nSVar:Ring:DB$ GainLife | LifeAmount$ 3\nOracle:Flash\\nWhen you cast this spell, you gain 3 life.";
    const STOP: &str = "Name:Test Ripple Stop\nManaCost:U\nTypes:Instant\nK:Replicate:1\nA:SP$ Counter | TargetType$ Spell.Colorless,Triggered | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Replicate {1}\\nCounter target triggered ability or colorless spell.";
    let mut sc = setup(2, &[BELL, STOP]);
    sc.card(B, Hand, "Test Reef Bell");
    sc.card(A, Hand, "Test Ripple Stop");
    let mut s = Script::new(sc.build());
    s.pass().cast("Test Reef Bell").pay();
    assert_eq!(s.st.stack.len(), 2);
    let spell = s.st.stack[0].id;
    let trigger = s.st.stack[1].id;
    s.pass().cast("Test Ripple Stop");
    choose(&mut s, 1, 1);
    s.target_object(spell)
        .pay()
        .pass_all()
        .target_object(trigger)
        .pass_all()
        .pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.player(B).life, 20);
    assert_eq!(s.count(|e| matches!(e, Event::Countered { .. })), 2);
    assert!(s.find(B, Graveyard, "Test Reef Bell").is_some());
}
