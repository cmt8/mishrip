//! D-1166. Expend counts actual spell mana before and after one payment.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, client::Seat, seat_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WATCH: &str = "Name:Test Lake Watch\nManaCost:2\nTypes:Enchantment\n\
 T:Mode$ ManaExpend | Amount$ 4 | Player$ You | TriggerZones$ Battlefield | Execute$ Heal | TriggerDescription$ Text.\n\
 SVar:Heal:DB$ GainLife | LifeAmount$ 3\nOracle:Text.";
const DRUM: &str = "Name:Test Lake Drum\nManaCost:1\nTypes:Artifact\nA:AB$ Draw | Cost$ 2 | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const ONE: &str = "Name:Test Lake Pebble\nManaCost:1\nTypes:Instant\nA:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const MANY: &str = "Name:Test Lake Ripple\nManaCost:X G\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const REDUCE: &str = "Name:Test Lake Discount\nManaCost:1\nTypes:Artifact\nS:Mode$ ReduceCost | Type$ Spell | ValidCard$ Sorcery | Activator$ You | Amount$ 2\nOracle:Text.";
const STOP: &str = "Name:Test Lake Silence\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const MORPH: &str =
    "Name:Test Lake Cat\nManaCost:5\nTypes:Creature Cat\nPT:4/4\nK:Morph:1\nOracle:Text.";
const CROWD: &str = "Name:Test Lake Chorus\nManaCost:2\nTypes:Instant\nK:Convoke\nA:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const KICK: &str = "Name:Test Lake Shout\nManaCost:1\nTypes:Instant\nK:Kicker:3\nA:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
fn scene(watch: &str, mana: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[watch, DRUM, ONE, MANY, REDUCE, STOP, MORPH, CROWD, KICK],
            &[],
        ),
        1166,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 20);
    }
    for _ in 0..mana {
        sc.card(A, Battlefield, "Forest");
    }
    sc
}
fn check(s: &Script, n: u32) {
    assert_eq!(s.st.mana_spent_on_spells_this_turn(A), n);
    for seat in [Seat::Player(A), Seat::Player(B), Seat::Spectator] {
        assert_eq!(
            seat_view(&s.st, seat).players[0].mana_spent_on_spells_this_turn,
            n
        );
    }
}
#[test]
fn prior_spells_count_even_when_countered_before_the_watcher_entered() {
    let mut sc = scene(WATCH, 6);
    sc.cards(
        A,
        Hand,
        &[
            "Test Lake Pebble",
            "Test Lake Watch",
            "Test Lake Pebble",
            "Test Lake Pebble",
        ],
    );
    sc.card(B, Hand, "Test Lake Silence");
    let mut s = Script::new(sc.build());
    s.cast("Test Lake Pebble")
        .pay()
        .pass()
        .cast("Test Lake Silence")
        .target("Test Lake Pebble")
        .pass_all();
    assert!(s.st.stack.is_empty());
    check(&s, 1);
    s.cast("Test Lake Watch").pay().pass_all();
    check(&s, 3);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for t in [&mut s, &mut replay] {
        t.cast("Test Lake Pebble").pay();
        check(t, 4);
        assert_eq!(t.st.stack.len(), 2);
        t.pass_all();
        assert_eq!(t.st.player(A).life, 43);
        t.pass_all().cast("Test Lake Pebble").pay();
        check(t, 5);
        assert_eq!(t.st.stack.len(), 1);
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}
#[test]
fn the_permanent_entering_too_late_cannot_retrigger_the_same_threshold() {
    let mut sc = scene(&WATCH.replace("ManaCost:2", "ManaCost:4"), 5);
    sc.cards(A, Hand, &["Test Lake Watch", "Test Lake Pebble"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Lake Watch")
        .pay()
        .pass_all()
        .cast("Test Lake Pebble")
        .pay();
    check(&s, 5);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 40);
}
#[test]
fn one_discounted_x_payment_can_cross_two_thresholds() {
    let watch=WATCH.replace("Oracle:Text.","T:Mode$ ManaExpend | Amount$ 2 | Player$ You | TriggerZones$ Battlefield | Execute$ Heal | TriggerDescription$ Text.\nOracle:Text.");
    let mut sc = scene(&watch, 5);
    let id = sc.card(A, Battlefield, "Test Lake Watch");
    sc.card(A, Battlefield, "Test Lake Discount");
    sc.card(B, Battlefield, "Test Lake Watch");
    sc.card(A, Hand, "Test Lake Ripple");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("Whenever you expend 4") && text.contains("Whenever you expend 2"),
        "{text}"
    );
    s.cast("Test Lake Ripple").x(6).pay();
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    check(&s, 5);
    s.respond(Response::Order(vec![0, 1]));
    assert_eq!(s.st.stack.len(), 3);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(A).life, 46);
    assert_eq!(s.st.player(B).life, 40);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 47);
}
#[test]
fn activations_and_convoke_are_not_mana_spent_on_spells() {
    let mut sc = scene(&WATCH.replace("Amount$ 4", "Amount$ 2"), 2);
    sc.cards(
        A,
        Battlefield,
        &[
            "Test Lake Watch",
            "Test Lake Drum",
            "Test Lake Cat",
            "Test Lake Cat",
        ],
    );
    sc.card(A, Hand, "Test Lake Chorus");
    let mut s = Script::new(sc.build());
    s.activate("Test Lake Drum").pay().pass_all();
    assert!(s.st.stack.is_empty());
    check(&s, 0);
    s.cast("Test Lake Chorus");
    while s.kind() == ChoiceKind::PayMana {
        s.pick("convoke", |_, o| matches!(o, OptionDesc::TapToPay { .. }));
    }
    assert_eq!(s.st.stack.len(), 1);
    check(&s, 0);
}
#[test]
fn additional_mana_counts_and_the_next_turn_starts_at_zero() {
    let mut sc = scene(WATCH, 4);
    sc.turn(A, Step::PostcombatMain);
    sc.card(A, Battlefield, "Test Lake Watch");
    sc.card(A, Hand, "Test Lake Shout");
    let mut s = Script::new(sc.build());
    s.cast("Test Lake Shout")
        .pick("kick", |_, o| matches!(o, OptionDesc::PayCost { .. }))
        .pay();
    check(&s, 4);
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    for _ in 0..6 {
        if s.st.turn.active == B {
            break;
        }
        s.pass_all();
    }
    assert_eq!(s.st.turn.active, B);
    check(&s, 0);
}
#[test]
fn a_face_down_spell_has_a_public_payment_and_no_public_name() {
    let mut sc = scene(&WATCH.replace("Amount$ 4", "Amount$ 3"), 3);
    sc.card(A, Battlefield, "Test Lake Watch");
    let id = sc.card(A, Hand, "Test Lake Cat");
    let mut s = Script::new(sc.build());
    s.pick(
        "morph",
        |_, o| matches!(o,OptionDesc::CastFaceDown{card,..} if *card==id),
    )
    .pay();
    assert_eq!(s.st.stack.len(), 2);
    check(&s, 3);
    for seat in [Seat::Player(B), Seat::Spectator] {
        let view = seat_view(&s.st, seat);
        assert!(view.players[0].named_casts.is_empty());
        assert!(view.stack[0].underneath.is_none());
    }
}
#[test]
fn optional_graveyard_target_is_announced_after_the_spell() {
    let watch=WATCH.replace("GainLife | LifeAmount$ 3","ChangeZone | ValidTgts$ Permanent.YouOwn | Origin$ Graveyard | Destination$ Hand | TargetMin$ 0 | TargetMax$ 1");
    let mut sc = scene(&watch, 4);
    sc.card(A, Battlefield, "Test Lake Watch");
    let ours = sc.card(A, Graveyard, "Test Lake Drum");
    sc.card(B, Graveyard, "Test Lake Cat");
    sc.card(A, Hand, "Test Lake Ripple");
    let mut s = Script::new(sc.build());
    s.cast("Test Lake Ripple").x(3).pay();
    assert_eq!(s.st.stack.len(), 2);
    s.target_object(ours).pass_all();
    assert!(s.find(A, Hand, "Test Lake Drum").is_some());
    assert_eq!(s.st.stack.len(), 1);
}
#[test]
fn unsupported_recipients_dynamic_amounts_and_extra_qualifiers_are_blocked() {
    for bad in [
        WATCH.replace("Amount$ 4", "Amount$ 0"),
        WATCH.replace("Amount$ 4", "Amount$ X"),
        WATCH.replace("Player$ You", "Player$ Opponent"),
        WATCH.replace("TriggerZones$ Battlefield", "TriggerZones$ Graveyard"),
        WATCH.replace("Execute$", "ValidCard$ Creature | Execute$"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn a_payment_is_already_visible_while_an_additional_cost_is_replaced() {
    let toll = "Name:Test Lake Toll\nManaCost:4\nTypes:Instant\n\
 A:SP$ GainLife | Cost$ 4 Discard<1/Card> | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
    let cat = "Name:Test Lake Dream\nManaCost:3\nTypes:Creature Cat\nPT:2/2\nK:Madness:2\n\
 R:Event$ Moved | ValidCard$ Card.Self | Destination$ Graveyard | ReplaceWith$ Move | Description$ Text.\n\
 SVar:Move:DB$ ChangeZone | Defined$ ReplacedCard | Origin$ All | Destination$ Exile\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[WATCH, toll, cat], &[]),
        1166,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.card(A, Battlefield, "Test Lake Watch");
    sc.cards(A, Battlefield, &["Forest"; 4]);
    sc.card(A, Hand, "Test Lake Toll");
    let hand = sc.card(A, Hand, "Test Lake Dream");
    let mut s = Script::new(sc.build());
    s.cast("Test Lake Toll")
        .pay()
        .pick("discard", |_, o| *o == OptionDesc::Card { card: hand });
    assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
    assert!(s.st.player(A).cast_this_turn.is_empty());
    check(&s, 4);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for t in [&mut s, &mut replay] {
        t.pick("exile",|g,o|matches!(o, OptionDesc::Replacement{ability,..} if !matches!(g.st.catalog.ability(*ability),card_model::AbilityDef::AlternativeCost(_))));
        check(t, 4);
        assert_eq!(t.st.stack.len(), 2);
        t.pass_all();
        assert_eq!(t.st.player(A).life, 43);
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}
