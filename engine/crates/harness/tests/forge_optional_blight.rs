//! D-1256. CR 118.8, 601.2b, 701.68, 707.10.
use card_model::{CounterKind as K, OptionalCostKind::Blight, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Frost Festival";
const SPELL: &str = "Name:Test Frost Festival\nManaCost:G\nTypes:Instant\n\
 S:Mode$ OptionalCost | Cost$ Blight<2> | ValidSA$ Spell | ValidCard$ Card.Self | EffectZone$ All\n\
 A:SP$ Draw | NumCards$ N | SubAbility$ Reward | SpellDescription$ Text.\n\
 SVar:Reward:DB$ GainLife | LifeAmount$ 3 | ConditionCheckSVar$ Paid\n\
 SVar:Paid:Count$OptionalGenericCostPaid.1.0\nSVar:N:Count$OptionalGenericCostPaid.2.1\nOracle:Text.";
const ELF: &str = "Name:Test Frost Elf\nManaCost:1\nTypes:Creature Elf\nPT:1/3\nOracle:Text.";
const COPY: &str = "Name:Test Frost Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
fn scene(spell: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[spell, ELF, COPY], &[]),
        1256,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 7);
    }
    sc.card(A, Hand, NAME);
    sc.card(A, Battlefield, "Forest");
    sc
}
fn choose(s: &mut Script, pay: bool) {
    assert_eq!(s.kind(), ChoiceKind::PayOptionalCost(Blight));
    assert_eq!(s.options().len(), 2);
    s.pick("optional payment", |_, o| {
        if pay {
            matches!(o,OptionDesc::PayCost {cost} if cost.blight==Some(2))
        } else {
            *o == OptionDesc::Decline
        }
    });
}
#[test]
fn cr_707_10_a_copy_knows_the_paid_branch_without_a_second_payment() {
    for paid in [false, true] {
        let mut sc = scene(SPELL);
        let elf = sc.card(A, Battlefield, "Test Frost Elf");
        sc.card(A, Hand, "Test Frost Echo");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
        assert!(
            text.contains("you may blight 2")
                && text.contains("2 if the blight cost was paid")
                && text.contains("if the blight cost was paid, you gain"),
            "{text}"
        );
        s.cast(NAME);
        choose(&mut s, paid);
        s.pay();
        if paid {
            assert_eq!(s.options(), [OptionDesc::Card { card: elf }]);
            s.respond(Response::Pick(vec![0]));
        }
        s.cast("Test Frost Echo").target(NAME).pay().pass_all();
        assert_eq!(s.st.stack.len(), 2);
        assert!(
            s.st.stack
                .iter()
                .all(|so| so.optional == paid.then_some(Blight))
        );
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for game in [&mut s, &mut saved] {
            game.pass_all().pass_all();
            assert_eq!(
                game.st.object(elf).counters_of(K::MinusOne),
                if paid { 2 } else { 0 }
            );
            assert_eq!(game.st.player(A).life, if paid { 46 } else { 40 });
            assert_eq!(game.st.zones.hands[0].len(), if paid { 4 } else { 2 });
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn cr_118_3_casting_remains_legal_if_the_extra_price_cannot_be_paid() {
    let mut sc = scene(SPELL);
    sc.card(B, Battlefield, "Test Frost Elf");
    let mut s = Script::new(sc.build());
    s.cast(NAME).pay().pass_all();
    assert_eq!(s.st.zones.hands[0].len(), 1);
    assert_eq!(s.st.player(A).life, 40);
}
#[test]
fn unsupported_costs_and_scopes_fail_closed() {
    for (from, to) in [
        ("Blight<2>", "Blight<0>"),
        ("Blight<2>", "Blight<X>"),
        ("Blight<2>", "Blight<2> PayLife<1>"),
        ("Card.Self", "Card.YouOwn"),
        ("EffectZone$ All", "EffectZone$ Graveyard"),
        ("ValidSA$ Spell", "ValidSA$ Activated"),
        (
            "OptionalGenericCostPaid.2.1",
            "OptionalGenericCostPaid.2.1.1",
        ),
    ] {
        assert!(
            !forge_test_blockers(&SPELL.replace(from, to)).is_empty(),
            "{to}"
        );
    }
}
const MODAL: &str = "Name:Test Frost Festival\nManaCost:G\nTypes:Instant\n\
 S:Mode$ OptionalCost | Cost$ Blight<2> | ValidSA$ Spell | ValidCard$ Card.Self | EffectZone$ All\n\
 A:SP$ Charm | Choices$ Chill,Warm | CharmNum$ Branch | AdditionalDescription$ Extra text.\n\
 SVar:Branch:Count$OptionalGenericCostPaid.2.1\n\
 SVar:Chill:DB$ Tap | ValidTgts$ Creature.OppCtrl | SpellDescription$ Text.\n\
 SVar:Warm:DB$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
#[test]
fn cr_700_2_only_offer_the_extra_cost_if_every_mode_is_legal() {
    use card_model::OptionalCostKind::BlightAllModes;
    for paid in [None, Some(true), Some(false)] {
        let mut sc = scene(MODAL);
        let elf = sc.card(A, Battlefield, "Test Frost Elf");
        let other = paid.map(|_| sc.card(B, Battlefield, "Test Frost Elf"));
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
        assert!(text.contains("choose all modes instead"), "{text}");
        s.cast(NAME);
        if let Some(yes) = paid {
            assert_eq!(s.kind(), ChoiceKind::PayOptionalCost(BlightAllModes));
            s.pick("choice", |_, o| {
                matches!(o, OptionDesc::PayCost { .. }) == yes
            });
        }
        if paid == Some(true) {
            s.target_object(other.unwrap())
                .pay()
                .respond(Response::Pick(vec![0]));
            assert_eq!(s.st.stack[0].modes, [0, 1]);
        } else {
            assert_eq!(s.kind(), ChoiceKind::ChooseModes);
            s.mode(1).pay();
            assert_eq!(s.st.stack[0].modes, [1]);
        }
        s.pass_all();
        assert_eq!(
            s.st.object(elf).counters_of(K::MinusOne),
            if paid == Some(true) { 2 } else { 0 }
        );
        assert_eq!(s.st.player(A).life, 43);
        if let Some(other) = other {
            assert_eq!(s.st.object(other).tapped, paid == Some(true));
        }
    }
    for bad in [
        MODAL.replace("Paid.2.1", "Paid.3.1"),
        MODAL.replace("Paid.2.1", "Paid.2.0"),
        MODAL.replace("CharmNum$ Branch", "CharmNum$ Branch | MinCharmNum$ 1"),
        MODAL.replace("Blight<2>", "Waterbend<2>"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
