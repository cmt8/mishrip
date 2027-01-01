//! D-467. See docs/rules-notes/d467-repeated-payments.md.
mod knowledge;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, client::Seat, seat_view,
    testing::Scenario, turn::Step, view::PublicPayment, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);
const SPELL: &str = "Name:Test Dust Spiral\nManaCost:X B B\nTypes:Sorcery\n\
    A:SP$ Repeat | MaxRepeat$ X | RepeatSubAbility$ Round | SpellDescription$ Text.\n\
    SVar:Round:DB$ GenericChoice | Defined$ Opponent | TempRemember$ Chooser | Choices$ Break,Drop | FallbackAbility$ Loss\n\
    SVar:Break:DB$ LoseLife | Defined$ Remembered | LifeAmount$ 3 | UnlessCost$ Sac<1/Permanent.nonLand/nonland permanent> | UnlessPayer$ Remembered\n\
    SVar:Drop:DB$ LoseLife | Defined$ Remembered | LifeAmount$ 3 | UnlessCost$ Discard<1/Card> | UnlessPayer$ Remembered\n\
    SVar:Loss:DB$ LoseLife | Defined$ Remembered | LifeAmount$ 3\nSVar:X:Count$xPaid\nSVar:AIPreference:SacCost$Permanent.nonLand | DiscardCost$Card\nOracle:Text.";
const ANIMAL: &str = "Name:Test Spring Mouse\nManaCost:1\nTypes:Creature Mouse\nPT:1/1\nOracle:";
const SECRET: &str = "Name:Test Winter Bloom\nManaCost:2\nTypes:Artifact\nOracle:";
const AURA: &str = "Name:Test Wax Coat\nManaCost:1\nTypes:Enchantment Aura\nK:Enchant:Creature\n\
    S:Mode$ Continuous | AffectedDefined$ Enchanted | Affected$ Creature | AddPower$ 1 | AddToughness$ 1 | Description$ Text.\nOracle:Text.";
const SEER: &str = "Name:Test Last Seer\nManaCost:2\nTypes:Creature Elf\nPT:1/1\n\
    T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Creature.Other | Execute$ Heal | TriggerDescription$ Text.\n\
    SVar:Heal:DB$ GainLife | LifeAmount$ 1\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(4),
        forge_test_catalog(&[SPELL, ANIMAL, SECRET, AURA, SEER], &[]),
        467,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C, D] {
        sc.library(p, "Forest", 5);
        sc.life(p, 20);
    }
    sc.cards(A, Battlefield, &["Swamp"; 5]);
    sc.card(A, Hand, "Test Dust Spiral");
    sc
}
fn start(sc: Scenario, n: u32) -> Script {
    let mut s = Script::new(sc.build());
    s.cast("Test Dust Spiral").x(n).pay().pass_all();
    s
}
fn choose(s: &mut Script, p: PlayerId, remaining: u32, payment: Option<ObjectId>) {
    assert_eq!(s.who(), p);
    assert_eq!(s.kind(), ChoiceKind::PayOrLose { life: 3, remaining });
    let pick = payment.map_or(OptionDesc::Decline, |card| OptionDesc::Card { card });
    s.pick("payment", |_, o| *o == pick);
}
#[test]
fn earlier_choices_are_public_but_the_discarded_card_waits_for_everyone() {
    let mut sc = setup();
    let card = sc.card(B, Hand, "Test Winter Bloom");
    let bear = sc.card(C, Battlefield, "Test Spring Mouse");
    let land = sc.card(C, Battlefield, "Forest");
    let other = sc.card(D, Hand, "Forest");
    let mut s = start(sc, 2);
    let own = seat_view(&s.st, Seat::Player(B));
    assert!(harness::text::option_line(&own, &OptionDesc::Card { card }).contains("Discard"));
    choose(&mut s, B, 2, Some(card));
    assert!(!s.options().contains(&OptionDesc::Card { card: land }));
    assert!(!s.options().contains(&OptionDesc::Card { card: other }));
    for seat in [Seat::Player(C), Seat::Player(D), Seat::Spectator] {
        let v = seat_view(&s.st, seat);
        assert_eq!(v.public_payments, [(B, PublicPayment::Discard)]);
        assert!(
            !serde_json::to_string(&v)
                .unwrap()
                .contains("Test Winter Bloom")
        );
        knowledge::Model::new(&s.st, seat).check_view(&s.st, &v);
    }
    choose(&mut s, C, 2, Some(bear));
    assert_eq!(s.find(B, Hand, "Test Winter Bloom"), Some(card));
    assert_eq!(s.find(C, Battlefield, "Test Spring Mouse"), Some(bear));
    s.st = load_json(&save_json(&s.st)).unwrap();
    let v = seat_view(&s.st, Seat::Player(D));
    assert_eq!(
        v.public_payments,
        [
            (B, PublicPayment::Discard),
            (C, PublicPayment::Sacrifice(bear))
        ]
    );
    let prompt = harness::text::decision_prompt(&v, s.decision());
    assert!(
        prompt.contains("Test Spring Mouse") && !prompt.contains("Test Winter Bloom"),
        "{prompt}"
    );
    choose(&mut s, D, 2, None);
    assert_eq!(s.count(|e| matches!(e, Event::Discarded { .. })), 1);
    assert_eq!(s.count(|e| matches!(e, Event::Sacrificed { .. })), 1);
    assert!(s.find(C, Graveyard, "Test Spring Mouse").is_some());
    assert_eq!(s.st.player(B).life, 20);
    assert_eq!(s.st.player(D).life, 17);
    let v = seat_view(&s.st, Seat::Player(D));
    assert_eq!(
        v.public_payments,
        [(B, PublicPayment::LoseLife), (C, PublicPayment::LoseLife)]
    );
    choose(&mut s, D, 1, Some(other));
    assert_eq!(s.st.player(A).life, 20);
    for p in [B, C, D] {
        assert_eq!(s.st.player(p).life, 17);
    }
    assert_eq!(s.count(|e| matches!(e, Event::Discarded { .. })), 2);
    assert!(seat_view(&s.st, Seat::Spectator).public_payments.is_empty());
}
#[test]
fn zero_and_no_resources_need_no_decisions() {
    for x in [0, 1, 3] {
        let mut sc = setup();
        if x == 0 {
            sc.card(B, Hand, "Forest");
        }
        let s = start(sc, x);
        assert_eq!(s.kind(), ChoiceKind::Priority);
        for p in [B, C, D] {
            assert_eq!(s.st.player(p).life, 20 - 3 * x as i32);
        }
        assert_eq!(s.st.player(A).life, 20);
    }
}
#[test]
fn no_state_based_check_between_iterations_even_at_zero_life() {
    let mut sc = setup();
    let bear = sc.card(B, Battlefield, "Test Spring Mouse");
    let coat = sc.card(B, Battlefield, "Test Wax Coat");
    sc.attach(coat, bear);
    sc.life(C, 3);
    let hand = sc.card(C, Hand, "Forest");
    let mut s = start(sc, 2);
    choose(&mut s, B, 2, Some(bear));
    choose(&mut s, C, 2, None);
    assert_eq!(s.st.player(C).life, 0);
    assert!(s.st.in_game(C));
    choose(&mut s, B, 1, Some(coat));
    choose(&mut s, C, 1, Some(hand));
    assert_eq!(s.count(|e| matches!(e, Event::Sacrificed { .. })), 2);
    assert_eq!(s.count(|e| matches!(e, Event::Discarded { .. })), 1);
    assert!(!s.st.in_game(C));
}
#[test]
fn a_departing_watcher_sees_simultaneous_deaths_but_not_later_ones() {
    let mut sc = setup();
    let watcher = sc.card(B, Battlefield, "Test Last Seer");
    let first = sc.card(C, Battlefield, "Test Spring Mouse");
    let later = sc.card(C, Battlefield, "Test Spring Mouse");
    let mut s = start(sc, 2);
    choose(&mut s, B, 2, Some(watcher));
    choose(&mut s, C, 2, Some(first));
    assert_eq!(s.st.stack.len(), 1);
    choose(&mut s, C, 1, Some(later));
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.player(B).life, 17);
    s.pass_all();
    assert_eq!(s.st.player(B).life, 18);
}
#[test]
fn reject_unmatched_players_payments_fallbacks_and_counts() {
    for (before, after) in [
        ("Count$xPaid", "Number$2"),
        ("Sac<1/Permanent.nonLand", "Sac<1/Creature"),
        ("Defined$ Opponent", "Defined$ You"),
        ("Discard<1/Card>", "Discard<2/Card>"),
        (
            "LifeAmount$ 3 | UnlessCost$ Sac",
            "LifeAmount$ 4 | UnlessCost$ Sac",
        ),
        ("UnlessPayer$ Remembered", "UnlessPayer$ You"),
        ("Break,Drop", "Break,Drop,Drop"),
        (
            "SacCost$Permanent.nonLand | DiscardCost$Card",
            "DB$ Draw | NumCards$ 1",
        ),
        ("AIPreference:", "UnknownPreference:"),
        ("DiscardCost$Card", "DiscardCost$Card | ValidTgts$ Player"),
        (
            "FallbackAbility$ Loss",
            "FallbackAbility$ Loss | Optional$ True",
        ),
    ] {
        let bad = SPELL.replace(before, after);
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
