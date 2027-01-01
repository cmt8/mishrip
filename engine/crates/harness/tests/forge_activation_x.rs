//! CR 107.3a, 107.3i, 107.3k, 602.2b. See docs/rules-notes/d185-activation-x.md.
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::*;
use engine_core::{ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const BOW: &str = "Name:Test Copper Bow\nManaCost:2\nTypes:Artifact\n\
    A:AB$ DealDamage | Cost$ X X U T | ValidTgts$ Player | NumDmg$ X | SpellDescription$ Text.\n\
    SVar:X:Count$xPaid\nOracle:Text.";
const VASE: &str = "Name:Test Crystalline Vase\nManaCost:X\nTypes:Artifact\n\
    A:AB$ Draw | Cost$ X Sac<1/CARDNAME> | NumCards$ X | SubAbility$ Mend | SpellDescription$ Text.\n\
    SVar:Mend:DB$ GainLife | LifeAmount$ X\nSVar:X:Count$xPaid\nOracle:Text.";
const SONG: &str = "Name:Test Last Song\nManaCost:3\nTypes:Creature Bard\nPT:2/2\n\
    A:AB$ GainLife | Cost$ X U Discard<1/CARDNAME> | ActivationZone$ Hand | LifeAmount$ X | SpellDescription$ Text.\n\
    SVar:X:Count$xPaid\nOracle:Text.";
const TRADE: &str = "Name:Test Even Trade\nManaCost:X U\nTypes:Sorcery\n\
    A:SP$ Draw | Cost$ X U PayLife<X> | NumCards$ X | SpellDescription$ Text.\n\
    SVar:X:Count$xPaid\nOracle:Text.";

fn scene(lands: u32) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[BOW, VASE, SONG, TRADE], &[]),
        27,
    );
    for p in [P, Q] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(P, Step::PrecombatMain);
    for _ in 0..lands {
        sc.card(P, Battlefield, "Island");
    }
    sc
}

#[test]
fn double_x_counts_twice_and_is_paid_once_after_targets() {
    let mut sc = scene(6);
    let bow = sc.card(P, Battlefield, "Test Copper Bow");
    let mut s = Script::new(sc.build());
    s.activate("Test Copper Bow");
    assert_eq!(s.kind(), ChoiceKind::ChooseX);
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 2 });
    let before = s.st.state_hash();
    assert!(engine_core::step(&mut s.st, Response::Number(3)).is_err());
    assert_eq!(before, s.st.state_hash());
    s.x(2);
    assert_eq!(s.kind(), ChoiceKind::ChooseTargets { slot: 0 });
    assert!(!s.st.object(bow).tapped);
    let mut saved = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for game in [&mut s, &mut saved] {
        game.target_player(Q).pay();
        assert!(game.st.object(bow).tapped);
        assert_eq!(game.st.stack.last().unwrap().x, 2);
        assert_eq!(
            game.count(|e| matches!(
                e,
                Event::ManaPaid {
                    player: P,
                    amount: 5,
                    ..
                }
            )),
            1
        );
        game.pass_all();
        assert_eq!(game.st.player(Q).life, 38);
    }
    assert_eq!(s.count(|e| matches!(e, Event::XChosen { x: 2, .. })), 1);
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn zero_is_legal_only_with_the_fixed_cost() {
    let mut sc = scene(0);
    sc.card(P, Battlefield, "Test Copper Bow");
    sc.card(P, Battlefield, "Forest");
    let s = Script::new(sc.build());
    assert!(!s.has(|_, o| matches!(o, OptionDesc::ActivateAbility { .. })));
    let mut sc = scene(1);
    let bow = sc.card(P, Battlefield, "Test Copper Bow");
    let mut s = Script::new(sc.build());
    s.activate("Test Copper Bow");
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 0 });
    s.x(0).target_player(Q).pay().pass_all();
    assert_eq!(s.st.player(Q).life, 40);
    assert!(s.st.object(bow).tapped);
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::ManaPaid {
                player: P,
                amount: 1,
                ..
            }
        )),
        1
    );
}

#[test]
fn a_new_value_survives_the_sacrifice_and_reaches_both_instructions() {
    let mut sc = scene(5);
    sc.card(P, Hand, "Test Crystalline Vase");
    let mut s = Script::new(sc.build());
    s.cast("Test Crystalline Vase").x(1).pay().pass_all();
    s.activate("Test Crystalline Vase");
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 4 });
    s.x(3).pay();
    assert!(s.find(P, Graveyard, "Test Crystalline Vase").is_some());
    assert_eq!(s.st.stack.last().unwrap().x, 3);
    s.pass_all();
    assert_eq!(s.st.zones.hands[P.index()].len(), 3);
    assert_eq!(s.st.player(P).life, 43);
}

#[test]
fn channel_from_the_hand_uses_the_activation_value() {
    let mut sc = scene(4);
    sc.card(P, Hand, "Test Last Song");
    let mut s = Script::new(sc.build());
    s.activate("Test Last Song").x(3).pay();
    assert!(s.find(P, Graveyard, "Test Last Song").is_some());
    s.pass_all();
    assert_eq!(s.st.player(P).life, 43);
}

#[test]
fn a_printed_x_and_additional_life_payment_share_one_value() {
    let mut sc = scene(5);
    sc.card(P, Hand, "Test Even Trade");
    let mut s = Script::new(sc.build());
    s.cast("Test Even Trade");
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 4 });
    s.x(4).pay();
    assert_eq!(s.st.player(P).life, 36);
    assert_eq!(s.count(|e| matches!(e, Event::XChosen { x: 4, .. })), 1);
    s.pass_all();
    assert_eq!(s.st.zones.hands[P.index()].len(), 4);
}

#[test]
fn no_borrowing_the_spell_value_or_ignoring_payment_limits() {
    for card in [
        BOW.replace("X X U", "XMin1 U"),
        BOW.replace("X X U T", "X U T | XColor$ Blue"),
        BOW.replace("Count$xPaid", "Count$YourLifeTotal"),
        VASE.replace("Cost$ X Sac", "Cost$ 1 Sac"),
        TRADE.replace("Cost$ X U", "Cost$ X X U"),
        BOW.replace(
            "DealDamage | Cost$ X X U T | ValidTgts$ Player | NumDmg$ X",
            "Mana | Cost$ X T | Produced$ U",
        ),
        TRADE.replace(
            "A:SP$ Draw | Cost$ X U PayLife<X>",
            "K:Buyback:X\nA:SP$ Draw",
        ),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}

// D-638. CR 118.3, 400.3, 602.2b. Test the same permanent across two zones.
const FOX: &str = "Name:Test Memory Fox\nManaCost:1 U\nTypes:Legendary Creature Fox\nPT:1/3\n\
    A:AB$ Draw | Cost$ 1 T Return<1/CARDNAME> | NumCards$ 1 | SpellDescription$ Text.\n\
    A:AB$ ChangeZone | Cost$ X X U Discard<1/NICKNAME> | ActivationZone$ Hand | Origin$ Graveyard | Destination$ Hand | ValidTgts$ Card.nonLegendary+YouOwn | TargetMin$ X | TargetMax$ X | SpellDescription$ Text.\n\
    SVar:X:Count$xPaid\nOracle:Text.";
const ERASE: &str = "Name:Test Forgetful Flare\nManaCost:0\nTypes:Instant\n\
    A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";

fn fox_scene(lands: u32) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[FOX, ERASE], &[]),
        638,
    );
    for p in [P, Q] {
        sc.library(p, "Forest", 10);
    }
    for _ in 0..lands {
        sc.card(P, Battlefield, "Island");
    }
    sc.turn(P, Step::PrecombatMain);
    sc
}

#[test]
fn returning_a_borrowed_source_is_a_cost_and_the_ability_still_resolves() {
    let mut sc = fox_scene(1);
    let source = sc.card(Q, Battlefield, "Test Memory Fox");
    let fox = sc.st.objects.get_mut(&source).unwrap();
    // The control change took place before this turn (CR 302.6).
    fox.controller = P;
    fox.last_controller = P;
    let mut s = Script::new(sc.build());
    let text = card_model::describe::rules_text(s.st.card_def(source))
        .join(" ")
        .to_lowercase();
    assert!(text.contains("to its owner's hand"), "{text}");
    s.activate("Test Memory Fox").pay();
    assert_eq!(s.st.stack.len(), 1);
    assert!(s.find(Q, Hand, "Test Memory Fox").is_some());
    assert!(s.find(P, Hand, "Test Memory Fox").is_none());
    s.pass_all();
    assert_eq!(s.st.zones.hands[P.index()].len(), 1);
    assert_eq!(s.st.zones.hands[Q.index()].len(), 1);
}

#[test]
fn returning_x_legal_cards_uses_only_ones_in_the_graveyard_before_payment() {
    let mut sc = fox_scene(7);
    let source = sc.card(P, Hand, "Test Memory Fox");
    sc.card(P, Hand, "Test Forgetful Flare");
    sc.card(P, Graveyard, "Test Memory Fox");
    sc.card(Q, Graveyard, "Island");
    sc.card(P, Graveyard, "Forest");
    let target = sc.card(P, Graveyard, "Island");
    let mut s = Script::new(sc.build());
    let text = card_model::describe::rules_text(s.st.card_def(source))
        .join(" ")
        .to_lowercase();
    assert!(
        text.contains("return x target nonlegendary cards from your graveyard to your hand"),
        "{text}"
    );
    s.activate("Test Memory Fox");
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 2 });
    let before = s.st.state_hash();
    assert!(engine_core::step(&mut s.st, Response::Number(3)).is_err());
    assert_eq!(s.st.state_hash(), before);
    s.x(2);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 2, max: 2 });
    s.respond(Response::Pick(vec![0, 1])).pay();
    assert_eq!(s.st.zones.graveyards[P.index()].len(), 4);
    assert_eq!(
        s.st.zones
            .battlefield
            .iter()
            .filter(|&&o| s.st.object(o).tapped)
            .count(),
        5
    );
    s.cast("Test Forgetful Flare")
        .target_object(target)
        .pass_all()
        .pass_all();
    assert!(s.find(P, Exile, "Island").is_some());
    assert!(s.find(P, Hand, "Forest").is_some());
    assert!(s.find(P, Hand, "Test Memory Fox").is_none());
    assert!(s.find(Q, Graveyard, "Island").is_some());
}

#[test]
fn zero_x_is_legal_without_graveyard_cards() {
    let mut sc = fox_scene(1);
    sc.card(P, Hand, "Test Memory Fox");
    let mut s = Script::new(sc.build());
    s.activate("Test Memory Fox").x(0).pay().pass_all();
    assert!(s.find(P, Graveyard, "Test Memory Fox").is_some());
}

#[test]
fn cannot_spend_the_same_permanent_twice_or_return_from_other_zones() {
    for card in [
        FOX.replace("1 T Return", "1 T Sac<1/CARDNAME> Return"),
        FOX.replace("1 T Return", "1 T Exile<1/CARDNAME> Return"),
        FOX.replace("1 T Return", "1 T Return<1/CARDNAME> Return"),
        FOX.replace("1 T Return", "1 Return")
            .replace("NumCards$ 1", "ActivationZone$ Hand | NumCards$ 1"),
        FOX.replace("YouOwn", "OppOwn"),
        FOX.replace("TargetMin$ X", "TargetMin$ 1"),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}
