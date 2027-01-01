//! D-2617. The target is one player, the saved group is the actual tap event.
use card_model::{CounterKind as K, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Cold Current";
const SPELL:&str="Name:Test Cold Current
ManaCost:0
Types:Sorcery
A:SP$ TapAll | ValidCards$ Creature | ValidTgts$ Player | RememberTapped$ True | SubAbility$ Ask
SVar:Ask:DB$ ChooseNumber | Max$ Stock | ListTitle$ payment | SubAbility$ Spend
SVar:Spend:DB$ PutCounter | UnlessCost$ PayEnergy<N> | UnlessPayer$ You | UnlessSwitched$ True | Choices$ Creature.IsRemembered | ChoiceAmount$ N | MinChoiceAmount$ 0 | ChoiceTitle$ Recipients | CounterType$ STUN
SVar:Stock:Count$YourCountersEnergy
SVar:N:Count$ChosenNumber
Oracle:Text.";
const BIRD: &str =
    "Name:Test Cold Bird\nManaCost:1\nTypes:Creature Bird\nPT:1/2\nK:Shroud\nOracle:Shroud";
const BEAR: &str = "Name:Test Cold Bear\nManaCost:3\nTypes:Creature Bear\nPT:2/2\nS:Mode$ CantPutCounter | ValidCard$ Card.Self+inZoneBattlefield | Description$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Cold Mist\nManaCost:1\nTypes:Enchantment\nR:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ Twice | Description$ Text.\nSVar:Twice:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ X\nSVar:X:ReplaceCount$CounterNum/Twice\nOracle:Text.";
fn scene(energy: u32) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SPELL, BIRD, BEAR, DOUBLE], &[]),
        2617,
    );
    for player in [A, B] {
        sc.library(player, "Island", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    if energy > 0 {
        sc.st.players[A.index()].counters.insert(K::ENERGY, energy);
    }
    sc.st.players[B.index()].counters.insert(K::ENERGY, 9);
    sc.card(A, Hand, NAME);
    sc
}
fn bird(sc: &mut Scenario, owner: PlayerId) -> ObjectId {
    sc.card(owner, Battlefield, "Test Cold Bird")
}
fn cast(sc: Scenario, player: PlayerId) -> Script {
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap()))
        .join(" ")
        .to_lowercase();
    assert!(
        text.contains("target player") && text.contains("tapped this way") && text.contains("stun"),
        "{text}"
    );
    s.cast(NAME).target_player(player).pass_all();
    s
}
fn restore(s: &Script) -> Script {
    Script::new(load_json(&save_json(&s.st)).unwrap())
}
#[test]
fn preserve_the_actual_taps_across_both_choices_and_allow_fewer_recipients_than_paid() {
    let mut sc = scene(5);
    let our = bird(&mut sc, A);
    let first = bird(&mut sc, B);
    let already = bird(&mut sc, B);
    sc.tapped(already);
    let last = bird(&mut sc, B);
    let barred = sc.card(B, Battlefield, "Test Cold Bear");
    sc.card(B, Battlefield, "Test Cold Mist");
    let mut s = cast(sc, B);
    assert_eq!((s.who(), s.kind()), (A, ChoiceKind::SpendEnergy));
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 5 });
    assert!(!s.st.object(our).tapped);
    for id in [first, already, last, barred] {
        assert!(s.st.object(id).tapped);
    }
    let mut saved = restore(&s);
    for g in [&mut s, &mut saved] {
        g.respond(Response::Number(4)).pay();
        assert_eq!(g.st.player(A).counters_of(K::ENERGY), 1);
        assert_eq!(g.st.player(B).counters_of(K::ENERGY), 9);
        assert_eq!(g.st.player(A).energy_removed_this_turn, 4);
        assert_eq!(
            g.kind(),
            ChoiceKind::ChooseForCounters {
                kind: K::STUN,
                count: 1
            }
        );
        assert_eq!(g.decision().prim, Primitive::PickN { min: 0, max: 2 });
        let prompt =
            harness::text::decision_prompt(&engine_core::player_view(&g.st, A), g.decision());
        assert!(
            prompt.contains("up to 2 creatures") && !prompt.contains("you control"),
            "{prompt}"
        );
        assert_eq!(
            g.options(),
            [
                OptionDesc::Card { card: first },
                OptionDesc::Card { card: last }
            ]
        );
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
    let mut saved = restore(&s);
    for g in [&mut s, &mut saved] {
        g.respond(Response::Pick(vec![1]));
        assert_eq!(g.kind(), ChoiceKind::Priority);
        assert_eq!(g.st.object(last).counters_of(K::STUN), 2);
        for id in [first, already, our, barred] {
            assert_eq!(g.st.object(id).counters_of(K::STUN), 0);
        }
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn payment_zero_still_taps_and_empty_sets_do_not_stop_payment() {
    for (available, pay, any) in [(3, 0, true), (0, 0, true), (2, 2, false)] {
        let mut sc = scene(available);
        let host = bird(&mut sc, A);
        if !any {
            sc.tapped(host);
        }
        let mut s = cast(sc, A);
        if available > 0 {
            s.respond(Response::Number(pay)).pay();
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.st.object(host).tapped);
        assert_eq!(s.st.object(host).counters_of(K::STUN), 0);
        assert_eq!(s.st.player(A).counters_of(K::ENERGY), available - pay);
    }
}
#[test]
fn cannot_choose_more_than_paid_or_refund_for_choosing_none() {
    for any in [false, true] {
        let mut sc = scene(2);
        let one = bird(&mut sc, B);
        let two = bird(&mut sc, B);
        let mut s = cast(sc, B);
        s.respond(Response::Number(1)).pay();
        assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
        let prompt =
            harness::text::decision_prompt(&engine_core::player_view(&s.st, A), s.decision());
        assert!(
            prompt.contains("up to one creature") && !prompt.contains("you control"),
            "{prompt}"
        );
        s.respond(Response::Pick(if any { vec![0] } else { vec![] }));
        assert_eq!(s.st.object(one).counters_of(K::STUN), u32::from(any));
        assert_eq!(s.st.object(two).counters_of(K::STUN), 0);
        assert_eq!(s.st.player(A).counters_of(K::ENERGY), 1);
    }
}
#[test]
fn reject_mismatched_limits_prices_and_recipients() {
    assert!(forge_test_blockers(SPELL).is_empty());
    for bad in [
        SPELL.replace("PayEnergy<N>", "PayEnergy<X>"),
        SPELL.replace("Count$ChosenNumber", "Count$Valid Creature"),
        SPELL.replace("UnlessPayer$ You", "UnlessPayer$ Targeted"),
        SPELL.replace("MinChoiceAmount$ 0", "MinChoiceAmount$ 1"),
        SPELL.replace("Creature.IsRemembered", "Creature.YouCtrl"),
        SPELL.replace("STUN", "P1P1"),
        SPELL.replace("ValidTgts$ Player", "ValidTgts$ Opponent"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
