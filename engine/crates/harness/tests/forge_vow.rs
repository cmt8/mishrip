//! D-704. See docs/rules-notes/d704-vow.md.
use card_model::{CardType, CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Moon Accord";
const VOW: &str = "Name:Test Moon Accord\nManaCost:0\nTypes:Sorcery\n\
A:SP$ RepeatEach | RepeatPlayers$ Player | RepeatSubAbility$ Leave | SubAbility$ Shield | SpellDescription$ Text.\n\
SVar:Leave:DB$ PutCounter | Choices$ Creature.ControlledBy Player.IsRemembered | ChoiceTitle$ Pick one | Chooser$ Player.IsRemembered | Placer$ Player.IsRemembered | CounterType$ VOW | CounterNum$ 1 | RememberCards$ True | SubAbility$ Rest\n\
SVar:Rest:DB$ SacrificeAll | ValidCards$ Creature.!IsRemembered+ControlledBy Player.IsRemembered\n\
SVar:Shield:DB$ Effect | RememberObjects$ Remembered | StaticAbilities$ Peace | ForgetOnMoved$ Battlefield | ForgetCounter$ VOW | Duration$ Permanent | SubAbility$ Forget\n\
SVar:Peace:Mode$ CantAttack | ValidCard$ Card.IsRemembered | Target$ You,Planeswalker.YouCtrl | Description$ Text.\n\
SVar:Forget:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const BEAR: &str = "Name:Test Moon Bear\nManaCost:1\nTypes:Creature Bear\nPT:1/1\nOracle:";
const CUB: &str =
    "Name:Test Moon Cub\nManaCost:1\nTypes:Creature Bear\nPT:1/1\nK:Hexproof\nOracle:Hexproof";
const WALKER: &str = "Name:Test Moon Mask\nManaCost:1\nTypes:Legendary Planeswalker Ajani\nLoyalty:5\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Moon Theft\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const REPLACE: &str = "Name:Test Moon Exchange\nManaCost:0\nTypes:Instant\nA:SP$ RemoveCounter | ValidTgts$ Permanent | CounterType$ VOW | CounterNum$ 1 | SubAbility$ Add | SpellDescription$ Text.\nSVar:Add:DB$ PutCounter | Defined$ Targeted | CounterType$ VOW | CounterNum$ 1\nOracle:Text.";
const DOUBLE: &str = "Name:Test Moon Mirror\nManaCost:0\nTypes:Enchantment\nR:Event$ AddCounter | ActiveZones$ Battlefield | ValidSource$ You | ValidObject$ Permanent.inZoneBattlefield,Player | ReplaceWith$ Twice | Description$ Text.\nSVar:Twice:DB$ ReplaceCounter | Amount$ ReplaceCount$CounterNum/Twice\nOracle:Text.";
fn scene() -> Scenario {
    let phase = "Name:Test Moon Fog\nManaCost:0\nTypes:Instant\nA:SP$ Phases | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[VOW, BEAR, CUB, WALKER, TAKE, REPLACE, DOUBLE, phase], &[]),
        704,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc.card(A, Hand, NAME);
    sc
}
fn next_attack(s: &mut Script) {
    for _ in 0..40 {
        if s.kind() != ChoiceKind::Priority {
            break;
        }
        s.pass_all();
    }
    assert_eq!(s.kind(), ChoiceKind::DeclareAttackers);
    assert_eq!(s.who(), B);
}
fn attack(s: &Script, attacker: ObjectId, defender: PlayerId) -> bool {
    s.has(|_, o| *o == OptionDesc::Attack { attacker, defender })
}

#[test]
fn cr_101_4_players_choose_first_then_each_places_their_own_counter() {
    let mut sc = scene();
    let cub = sc.card(B, Battlefield, "Test Moon Cub");
    sc.card(B, Battlefield, "Test Moon Bear");
    sc.card(B, Battlefield, "Test Moon Mirror");
    let bear = sc.card(C, Battlefield, "Test Moon Bear");
    sc.card(C, Battlefield, "Test Moon Cub");
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        words.contains("a vow counter")
            && words.contains("planeswalkers you control for as long as"),
        "{words}"
    );
    s.cast(NAME).pay().pass_all();
    assert_eq!(s.who(), B);
    assert_eq!(
        s.kind(),
        ChoiceKind::KeepPermanent {
            controller: B,
            kind: CardType::Creature
        }
    );
    s.pick("choose hexproof", |_, o| {
        *o == OptionDesc::Card { card: cub }
    });
    assert_eq!(s.who(), C);
    assert_eq!(player_view(&s.st, C).public_choices, [(B, vec![cub])]);
    assert!(s.st.object(cub).counters.is_empty());
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick("survivor", |_, o| *o == OptionDesc::Card { card: bear });
        assert_eq!(g.count(|e| matches!(e, Event::Sacrificed { .. })), 2);
        assert_eq!(g.st.object(cub).counters[&CounterKind::VOW], 2);
        assert_eq!(g.st.object(bear).counters[&CounterKind::VOW], 1);
        let view = player_view(&g.st, B);
        assert_eq!(view.lasting.len(), 2);
        assert!(
            view.lasting
                .iter()
                .all(|e| e.while_counter == Some(CounterKind::VOW) && e.controller == A)
        );
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn cr_508_1c_the_original_caster_and_their_planeswalkers_stay_protected_after_a_control_change() {
    let mut sc = scene();
    let stolen = sc.card(A, Battlefield, "Test Moon Bear");
    let mask = sc.card(A, Battlefield, "Test Moon Mask");
    sc.counters(mask, CounterKind::LOYALTY, 5);
    sc.card(B, Hand, "Test Moon Theft");
    let mut s = Script::new(sc.build());
    s.cast(NAME)
        .pay()
        .pass_all()
        .pass()
        .cast("Test Moon Theft")
        .target("Test Moon Bear")
        .pay()
        .pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    next_attack(&mut saved);
    assert!(!attack(&saved, stolen, A));
    assert!(!saved.has(|_, o| *o
        == OptionDesc::AttackPlaneswalker {
            attacker: stolen,
            planeswalker: mask
        }));
    assert!(attack(&saved, stolen, C));
}
#[test]
fn cr_611_2b_only_removing_the_last_counter_ends_the_rule_even_if_immediately_replaced() {
    for previous in [false, true] {
        let mut sc = scene();
        let bear = sc.card(B, Battlefield, "Test Moon Bear");
        if previous {
            sc.counters(bear, CounterKind::VOW, 1);
        }
        sc.card(A, Hand, "Test Moon Exchange");
        let mut s = Script::new(sc.build());
        s.cast(NAME)
            .pay()
            .pass_all()
            .cast("Test Moon Exchange")
            .target("Test Moon Bear")
            .pay()
            .pass_all();
        assert_eq!(
            s.st.object(bear).counters[&CounterKind::VOW],
            if previous { 2 } else { 1 }
        );
        assert_eq!(player_view(&s.st, C).lasting.len(), usize::from(previous));
        next_attack(&mut s);
        assert_eq!(attack(&s, bear, A), !previous);
        assert!(attack(&s, bear, C));
    }
}
#[test]
fn cr_702_26f_phasing_ends_a_vow_without_removing_its_counter() {
    let mut sc = scene();
    let bear = sc.card(B, Battlefield, "Test Moon Bear");
    sc.card(A, Hand, "Test Moon Fog");
    let mut s = Script::new(sc.build());
    s.cast(NAME).pay().pass_all();
    assert_eq!(player_view(&s.st, C).lasting.len(), 1);
    s.cast("Test Moon Fog").target_object(bear).pass_all();
    next_attack(&mut s);
    assert_eq!(s.st.object(bear).counters[&CounterKind::VOW], 1);
    assert!(attack(&s, bear, A));
}

#[test]
fn reject_a_different_placer_duration_target_or_expiry() {
    for bad in [
        VOW.replace("Placer$ Player.IsRemembered", "Placer$ You"),
        VOW.replace("Duration$ Permanent", "Duration$ EndOfTurn"),
        VOW.replace("Target$ You,Planeswalker.YouCtrl", "Target$ You"),
        VOW.replace("ForgetCounter$ VOW", "ForgetCounter$ CHARGE"),
        VOW.replace("CounterNum$ 1", "CounterNum$ 2"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
