//! D-2115. See docs/rules-notes/d2115-targeted-player-or-controller.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const PULSE: &str = "Test Returning Pulse";
const OFFER: &str = "Name:Test Returning Pulse\nManaCost:0\nTypes:Instant\n\
 A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 2 | SubAbility$ Repeat | SpellDescription$ Text.\n\
 SVar:Repeat:DB$ CopySpellAbility | Defined$ Parent | Controller$ TargetedOrController | Optional$ True | UnlessPayer$ TargetedOrController | UnlessCost$ G | UnlessSwitched$ True | MayChooseTarget$ True\nOracle:Text.";
const SCOUT: &str = "Name:Test Dusk Scout\nManaCost:B\nTypes:Creature Fox\nPT:2/4\nOracle:";
const SUMMON: &str = "Name:Test Veil\nManaCost:0\nTypes:Instant\n\
 A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 1 | SubAbility$ Make | SpellDescription$ Text.\n\
 SVar:Make:DB$ Token | TokenScript$ test_seed | TokenOwner$ TargetedOrController\nOracle:Text.";
const SEED: &str =
    "Name:Test Seed\nManaCost:no cost\nColors:green\nTypes:Creature Plant\nPT:0/1\nOracle:";
const THIEF: &str = "Name:Test Borrowed Roots\nManaCost:2\nTypes:Enchantment Aura\nK:Enchant:Creature\n\
 S:Mode$ Continuous | AffectedDefined$ Enchanted | GainControl$ You | Description$ Text.\n\
 A:AB$ Mana | Cost$ Sac<1/CARDNAME/this enchantment> | Produced$ G | SpellDescription$ Text.\nOracle:Text.";
const GUARD: &str = "Name:Test Quiet\nManaCost:0\nTypes:Instant\nA:SP$ PreventDamage | ValidTgts$ Any | Amount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const LEAVE: &str = "Name:Test Leave\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene(spell: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[spell, SCOUT, SUMMON, THIEF, GUARD, LEAVE],
            &[("test_seed", SEED)],
        ),
        2115,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 7);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, PULSE);
    sc
}
fn accept(s: &mut Script) {
    s.pick("accept", |_, o| {
        matches!(o, OptionDesc::Accept | OptionDesc::PayCost { .. })
    })
    .pay();
}
fn decline(s: &mut Script) {
    s.pick("decline", |_, o| *o == OptionDesc::Decline);
}
#[test]
fn player_can_pay_copy_retarget_and_pass_the_option_on() {
    let mut sc = scene(OFFER);
    for p in [B, C] {
        sc.card(p, Battlefield, "Forest");
    }
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, PULSE).unwrap())).join(" ");
    assert!(
        text.contains("that player or that permanent's controller")
            && text.contains("may copy this spell"),
        "{text}"
    );
    s.cast(PULSE).target_player(B).pay().pass_all();
    assert_eq!((s.who(), s.kind()), (B, ChoiceKind::PayUnlessCost));
    assert_eq!(s.st.player(B).life, 38);
    accept(&mut s);
    assert_eq!(
        (s.who(), s.kind()),
        (B, ChoiceKind::MayCopySpell { is_copy: false })
    );
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    decline(&mut saved);
    assert!(saved.st.stack.is_empty());
    assert!(
        saved
            .st
            .object(saved.find(B, Battlefield, "Forest").unwrap())
            .tapped
    );
    accept(&mut s);
    assert_eq!(s.who(), B);
    s.target_player(C);
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.stack[0].controller, B);
    s.pass_all();
    assert_eq!(s.st.player(C).life, 38);
    assert_eq!((s.who(), s.kind()), (C, ChoiceKind::PayUnlessCost));
    accept(&mut s);
    assert_eq!(s.kind(), ChoiceKind::MayCopySpell { is_copy: true });
    accept(&mut s);
    s.target_player(A).pass_all();
    assert_eq!(s.st.player(A).life, 38);
    assert!(s.st.stack.is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::CopiedOnStack { .. })), 2);
    assert_eq!(s.count(|e| matches!(e, Event::SpellCast { .. })), 1);
}
#[test]
fn control_changes_during_payment_do_not_change_the_payer() {
    let mut sc = scene(OFFER);
    let creature = sc.card(C, Battlefield, "Test Dusk Scout");
    let aura = sc.card(B, Battlefield, "Test Borrowed Roots");
    sc.attach(aura, creature);
    let mut s = Script::new(sc.build());
    assert_eq!(chars(&s.st, creature).controller, B);
    s.cast(PULSE).target_object(creature).pay().pass_all();
    assert_eq!((s.who(), s.kind()), (B, ChoiceKind::PayUnlessCost));
    accept(&mut s);
    assert_eq!(chars(&s.st, creature).controller, C);
    assert_eq!(
        (s.who(), s.kind()),
        (B, ChoiceKind::MayCopySpell { is_copy: false })
    );
    accept(&mut s);
    assert_eq!(s.who(), B);
    s.target_player(A);
    assert_eq!(s.st.stack[0].controller, B);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 38);
}
#[test]
fn a_discard_is_paid_even_when_copy_declined() {
    let mut sc = scene(&OFFER.replace("UnlessCost$ G", "UnlessCost$ Discard<1/Card>"));
    sc.card(B, Hand, "Forest");
    let mut s = Script::new(sc.build());
    s.cast(PULSE).target_player(B).pay().pass_all();
    accept(&mut s);
    s.pick("discard", |_, _| true);
    assert!(s.find(B, Graveyard, "Forest").is_some());
    assert_eq!(s.kind(), ChoiceKind::MayCopySpell { is_copy: false });
    decline(&mut s);
    assert!(s.st.stack.is_empty());
}
#[test]
fn prevention_leaves_the_offer_but_an_illegal_target_does_not() {
    for legal in [true, false] {
        let mut sc = scene(OFFER);
        sc.card(B, Battlefield, "Forest");
        let scout = sc.card(B, Battlefield, "Test Dusk Scout");
        let spell = if legal { "Test Quiet" } else { "Test Leave" };
        sc.card(A, Hand, spell);
        let mut s = Script::new(sc.build());
        s.cast(PULSE)
            .target_object(scout)
            .pay()
            .cast(spell)
            .target_object(scout)
            .pay()
            .pass_all()
            .pass_all();
        if legal {
            assert_eq!(s.st.object(scout).damage_marked, 0);
            assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
            decline(&mut s);
        }
        assert!(s.st.stack.is_empty());
        assert!(
            !s.st
                .object(s.find(B, Battlefield, "Forest").unwrap())
                .tapped
        );
    }
}
#[test]
fn a_nonpayment_action_uses_the_same_mixed_target_reference() {
    for player in [false, true] {
        let mut sc = scene(OFFER);
        let scout = sc.card(C, Battlefield, "Test Dusk Scout");
        sc.card(A, Hand, "Test Veil");
        let mut s = Script::new(sc.build());
        s.cast("Test Veil");
        if player {
            s.target_player(B);
        } else {
            s.target_object(scout);
        }
        s.pay().pass_all();
        let recipient = if player { B } else { C };
        let seed = s.find(recipient, Battlefield, "Test Seed").unwrap();
        assert_eq!(chars(&s.st, seed).controller, recipient);
    }
}
#[test]
fn mixed_player_and_walker_target_determines_both_followups() {
    let walker = "Name:Test Ember Watch\nManaCost:1\nTypes:Legendary Planeswalker Ajani\nLoyalty:3\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
    let spell = "Name:Test Ember Debt\nManaCost:0\nTypes:Instant\n\
    A:SP$ DealDamage | ValidTgts$ Player,Planeswalker | NumDmg$ 1 | SubAbility$ Toss | SpellDescription$ Text.\n\
    SVar:Toss:DB$ Discard | Defined$ TargetedOrController | NumCards$ 1 | Mode$ TgtChoose | SubAbility$ Break\n\
    SVar:Break:DB$ Sacrifice | Defined$ TargetedOrController | SacValid$ Permanent | Amount$ 1\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[spell, walker], &[]),
        2115,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
        sc.card(p, Hand, "Forest");
    }
    sc.card(A, Hand, "Test Ember Debt");
    let id = sc.card(B, Battlefield, "Test Ember Watch");
    sc.counters(id, card_model::CounterKind::LOYALTY, 3);
    let land = sc.card(B, Battlefield, "Swamp");
    let mut s = Script::new(sc.build());
    s.cast("Test Ember Debt").target_object(id).pay().pass_all();
    if s.kind() == ChoiceKind::Discard {
        assert_eq!(s.who(), B);
        s.pick("discard", |_, _| true);
    }
    assert_eq!(s.who(), B);
    assert_eq!(s.kind(), ChoiceKind::Sacrifice);
    s.pick(
        "sacrifice",
        |_, o| matches!(o,OptionDesc::Card{card} if *card==land),
    );
    assert!(s.find(B, Graveyard, "Swamp").is_some());
    assert!(s.find(B, Graveyard, "Forest").is_some());
    assert!(s.find(A, Hand, "Forest").is_some());
}
#[test]
fn no_unguarded_recursion_or_mismatched_payer() {
    for bad in [
        OFFER.replace("Optional$ True | ", ""),
        OFFER.replace("UnlessPayer$ TargetedOrController", "UnlessPayer$ You"),
        OFFER.replace("UnlessSwitched$ True", "UnlessSwitched$ False"),
        OFFER.replace("ValidTgts$ Any", "ValidTgts$ Creature"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
