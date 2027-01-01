//! D-1145. Mana that can pay only a cost containing {X}.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, mana::ManaType::Colorless,
    testing::Scenario, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const STORE: &str = "Name:Test Prism Vault\nManaCost:1\nTypes:Artifact\n\
 T:Mode$ SpellCast | ValidCard$ Card.hasXCost | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | Execute$ Bank | TriggerDescription$ Text.\n\
 SVar:Bank:DB$ PutCounter | CounterType$ CHARGE | CounterNum$ 2\n\
 A:AB$ Mana | Cost$ T | Produced$ Any | SpellDescription$ Text.\n\
 A:AB$ Mana | Cost$ T | Produced$ C | Amount$ Total | RestrictValid$ CostContainsX | SpellDescription$ Text.\n\
 SVar:Total:Count$CardCounters.CHARGE\nOracle:Text.";
const SPELL: &str = "Name:Test Variable Sun\nManaCost:X 2\nTypes:Instant\n\
 A:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
const FIXED: &str = "Name:Test Equal Sun\nManaCost:2\nTypes:Instant\n\
 A:SP$ GainLife | LifeAmount$ 5 | SpellDescription$ Text.\nOracle:Text.";
const KNOB: &str = "Name:Test Brass Knob\nManaCost:1\nTypes:Artifact\n\
 A:AB$ GainLife | Cost$ X 1 | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
const TITHE: &str = "Name:Test Bronze Clerk\nManaCost:0\nTypes:Creature Human\nPT:3/3\n\
 T:Mode$ SpellCast | ValidCard$ Card.nonCreature | ValidActivatingPlayer$ Player.Opponent | ActivatorThisTurnCast$ EQ1 | Execute$ Draw | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
 SVar:Draw:DB$ Draw | Defined$ You | UnlessCost$ X | UnlessPayer$ TriggeredActivator | NumCards$ 1\nSVar:X:Count$CardPower\nOracle:Text.";

fn game(spell: &str, knob: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[STORE, FIXED, spell, knob, TITHE], &[]),
        1145,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    let id = sc.card(A, Battlefield, "Test Prism Vault");
    sc.counters(id, CounterKind::CHARGE, 4);
    sc.card(A, Battlefield, "Test Brass Knob");
    sc.cards(A, Hand, &["Test Variable Sun", "Test Equal Sun"]);
    sc
}
fn left(s: &Script) -> u32 {
    s.st.player(A)
        .restricted_mana
        .iter()
        .map(|r| r.amount)
        .sum()
}

#[test]
fn the_fixed_part_is_eligible_even_when_x_is_zero() {
    for x in [0, 2] {
        let mut s = Script::new(game(SPELL, KNOB).build());
        let id = s.find(A, Battlefield, "Test Prism Vault").unwrap();
        let words = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            words.contains("Spend this mana only on costs that contain {X}"),
            "{words}"
        );
        assert!(!s.can_cast("Test Equal Sun"));
        s.cast("Test Variable Sun");
        assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 2 });
        s.x(x).tap("Test Prism Vault", Colorless);
        assert_eq!(left(&s), 2 - x);
        assert_eq!(s.st.stack.len(), 2);
        s.pass_all();
        assert_eq!(s.st.object(id).counters_of(CounterKind::CHARGE), 6);
        s.pass_all();
        assert_eq!(s.st.player(A).life, 40 + x as i32);
        assert!(!s.can_cast("Test Equal Sun"));
    }
}

#[test]
fn only_the_chosen_activation_cost_matters() {
    let mut s = Script::new(game(SPELL, KNOB).build());
    s.tap("Test Prism Vault", Colorless)
        .activate("Test Brass Knob")
        .x(3);
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut copy] {
        g.pay().pass_all();
        assert_eq!(left(g), 0);
        assert_eq!(g.st.player(A).life, 43);
    }
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
    let fixed = KNOB
        .replace("ManaCost:1", "ManaCost:X")
        .replace("Cost$ X 1", "Cost$ 2")
        .replace("LifeAmount$ X", "LifeAmount$ 2");
    let mut s = Script::new(game(SPELL, &fixed).build());
    s.tap("Test Prism Vault", Colorless);
    let knob = s.find(A, Battlefield, "Test Brass Knob").unwrap();
    assert!(!s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==knob)));
}

#[test]
fn replacing_the_mana_cost_removes_x_from_the_price_but_not_the_cast_trigger() {
    let alt=SPELL.replace("Types:Instant","Types:Instant\nS:Mode$ AlternativeCost | ValidSA$ Spell.Self | EffectZone$ All | Cost$ 2 | Description$ Text.");
    let mut s = Script::new(game(&alt, KNOB).build());
    assert!(!s.can_cast_with("Test Variable Sun"));
    s.tap("Test Prism Vault", Colorless);
    assert!(!s.can_cast_with("Test Variable Sun"));
    assert!(s.can_cast("Test Variable Sun"));
    let mut sc = game(&alt, KNOB);
    sc.cards(A, Battlefield, &["Forest", "Forest"]);
    let mut s = Script::new(sc.build());
    s.tap("Test Prism Vault", Colorless)
        .cast_with("Test Variable Sun")
        .pay();
    assert_eq!(left(&s), 4);
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all();
    let id = s.find(A, Battlefield, "Test Prism Vault").unwrap();
    assert_eq!(s.st.object(id).counters_of(CounterKind::CHARGE), 6);
}

#[test]
fn an_amount_determined_during_resolution_keeps_its_x_symbol() {
    let free = SPELL
        .replace("ManaCost:X 2", "ManaCost:0")
        .replace("LifeAmount$ X", "LifeAmount$ 1");
    let mut sc = game(&free, KNOB);
    sc.card(B, Battlefield, "Test Bronze Clerk");
    let mut s = Script::new(sc.build());
    s.cast("Test Variable Sun").pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
    s.pick("pay", |_, o| {
        matches!(o, OptionDesc::Accept | OptionDesc::PayCost { .. })
    })
    .tap("Test Prism Vault", Colorless);
    assert_eq!(left(&s), 1);
    assert_eq!(s.st.zones.list(Hand, B).len(), 0);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 41);
}

#[test]
fn mixed_or_incomplete_restrictions_remain_blocked() {
    for bad in [
        "CostContainsX,Spell",
        "Spell,CostContainsX",
        "CostContainsX.Creature",
        "CostContainsY",
    ] {
        let script = STORE.replace("CostContainsX", bad);
        assert!(!forge_test_blockers(&script).is_empty(), "{bad}");
    }
}
#[test]
fn a_chosen_additional_cost_can_share_mana_with_the_base_cost() {
    let kicked = SPELL.replace("Types:Instant", "Types:Instant\nK:Kicker:2");
    let mut s = Script::new(game(&kicked, KNOB).build());
    s.cast("Test Variable Sun")
        .pick("pay kicker", |_, o| matches!(o, OptionDesc::PayCost { .. }))
        .x(0)
        .pay();
    assert_eq!(left(&s), 0);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(A).life, 40);
}

#[test]
fn a_new_x_chosen_at_resolution_can_use_the_restricted_pool() {
    let crest = "Name:Test Brass Knob\nManaCost:3\nTypes:Artifact\n\
    T:Mode$ LifeGained | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Choose | TriggerDescription$ Text.\n\
    SVar:Choose:DB$ ChooseNumber | Defined$ You | Min$ 0 | Max$ Y | ListTitle$ How many? | AILogic$ OptionalDraw | SubAbility$ More\n\
    SVar:More:DB$ Draw | Defined$ You | NumCards$ X | UnlessCost$ X | UnlessPayer$ You | UnlessSwitched$ True\n\
    SVar:Y:TriggerCount$LifeAmount\nSVar:X:Count$ChosenNumber\n\
    Oracle:Whenever you gain life, you may pay {X}, where X is less than or equal to the amount of life you gained. If you do, draw X cards.";
    let free = SPELL
        .replace("ManaCost:X 2", "ManaCost:0")
        .replace("LifeAmount$ X", "LifeAmount$ 5");
    let mut s = Script::new(game(&free, crest).build());
    s.tap("Test Prism Vault", Colorless)
        .cast("Test Variable Sun")
        .pay()
        .pass_all()
        .pass_all();
    s.pick("accept", |_, o| matches!(o, OptionDesc::Accept));
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 4 });
    s.x(3).pay();
    assert_eq!(left(&s), 1);
    assert_eq!(s.st.zones.list(Hand, A).len(), 4);
}
