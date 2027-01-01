//! D-2480. CR 115.10a, 121.2c, 608.2c–e, 701.26b.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Crosscurrent";
const SPELL:&str="Name:Test Crosscurrent
ManaCost:0
Types:Instant
A:SP$ ChoosePlayer | Defined$ You | Choices$ Player.Opponent | SubAbility$ Read | SpellDescription$ Text.
SVar:Read:DB$ Draw | Defined$ .Chosen,You | NumCards$ 3 | SubAbility$ Pick
SVar:Pick:DB$ ChoosePlayer | Defined$ You | Choices$ Player.Opponent | SubAbility$ Refresh
SVar:Refresh:DB$ UntapAll | ValidCards$ Permanent.nonLand+YouCtrl,Permanent.nonLand+ChosenCtrl
Oracle:Text.";
const GEAR: &str = "Name:Test Wound Clock\nManaCost:1\nTypes:Artifact\nOracle:";
const REEF: &str = "Name:Test Clock Reef\nManaCost:no cost\nTypes:Artifact Land\nA:AB$ Mana | Cost$ T | Produced$ U | SpellDescription$ Text.\nOracle:Text.";
const EXTRA: &str = "Name:Test Spare Pages\nManaCost:1\nTypes:Enchantment\nR:Event$ Draw | ActiveZones$ Battlefield | ValidPlayer$ You | NotFirstCardInDrawStep$ True | ReplaceWith$ Read | Description$ Text.\nSVar:Read:DB$ Draw | NumCards$ 2 | Defined$ You\nOracle:Text.";
const VEIL: &str = "Name:Test Clock Shield\nManaCost:0\nTypes:Instant\nA:SP$ Pump | Defined$ Player | KW$ Hexproof | SpellDescription$ Text.\nOracle:Text.";
fn scene(n: u8) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(n),
        forge_test_catalog(&[SPELL, GEAR, REEF, EXTRA, VEIL], &[]),
        2480,
    );
    for i in 0..n {
        sc.library(PlayerId(i), "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, NAME);
    sc
}
fn choose(s: &mut Script, player: PlayerId) {
    assert_eq!((s.kind(), s.who()), (ChoiceKind::ChoosePlayer, A));
    s.pick("partner", |_, o| *o == OptionDesc::Player { player });
}
#[test]
fn first_partner_can_be_active_and_the_same_or_another_may_untap() {
    for partner in [B, C] {
        let mut sc = scene(3);
        sc.turn(B, Step::PrecombatMain);
        let a = sc.card(A, Battlefield, "Test Wound Clock");
        let b = sc.card(B, Battlefield, "Test Wound Clock");
        let c = sc.card(C, Battlefield, "Test Wound Clock");
        let land = sc.card(A, Battlefield, "Test Clock Reef");
        for id in [a, b, c, land] {
            sc.tapped(id);
        }
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
        assert_eq!(
            text.to_lowercase().matches("choose an opponent").count(),
            2,
            "{text}"
        );
        s.pass().pass().cast(NAME).pay().pass_all();
        assert!(s.st.zones.list(Hand, B).is_empty());
        choose(&mut s, B);
        let draws: Vec<_> = s
            .events
            .iter()
            .filter_map(|e| match e {
                Event::Drew { player, .. } => Some(*player),
                _ => None,
            })
            .collect();
        assert_eq!(draws, [B, B, B, A, A, A]);
        assert!(s.st.object(a).tapped);
        let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut copy] {
            choose(g, partner);
            assert!(!g.st.object(a).tapped);
            assert_eq!(g.st.object(b).tapped, partner != B);
            assert_eq!(g.st.object(c).tapped, partner != C);
            assert!(g.st.object(land).tapped);
        }
        assert_eq!(s.st.state_hash(), copy.st.state_hash());
    }
}
#[test]
fn replacements_finish_before_the_next_choice_and_stun_uses_the_ordinary_untap() {
    let mut sc = scene(3);
    sc.card(C, Battlefield, "Test Spare Pages");
    let gear = sc.card(C, Battlefield, "Test Wound Clock");
    sc.tapped(gear);
    sc.counters(gear, CounterKind::STUN, 1);
    let mut s = Script::new(sc.build());
    s.cast(NAME).pay().pass_all();
    choose(&mut s, C);
    assert_eq!(s.st.player(C).drawn_this_turn, 6);
    assert_eq!(s.st.object(gear).counters_of(CounterKind::STUN), 1);
    choose(&mut s, C);
    assert!(s.st.object(gear).tapped);
    assert_eq!(s.st.object(gear).counters_of(CounterKind::STUN), 0);
}
#[test]
fn duels_automatically_choose_the_opponent_even_through_hexproof() {
    let mut sc = scene(2);
    sc.card(B, Hand, "Test Clock Shield");
    let gear = sc.card(B, Battlefield, "Test Wound Clock");
    sc.tapped(gear);
    let mut s = Script::new(sc.build());
    s.cast(NAME)
        .pay()
        .pass()
        .cast("Test Clock Shield")
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(B).drawn_this_turn, 3);
    assert!(!s.st.object(gear).tapped);
}
#[test]
fn malformed_second_chooser_or_pair_stays_blocked() {
    for (from, to) in [
        ("NumCards$ 3", "NumCards$ 0"),
        (".Chosen,You", "You"),
        (
            "Choices$ Player.Opponent | SubAbility$ Refresh",
            "Choices$ Player | SubAbility$ Refresh",
        ),
        ("nonLand+ChosenCtrl", "ChosenCtrl"),
        ("nonLand+YouCtrl", "nonLand+OppCtrl"),
    ] {
        assert!(
            !forge_test_blockers(&SPELL.replace(from, to)).is_empty(),
            "{from}"
        );
    }
}
