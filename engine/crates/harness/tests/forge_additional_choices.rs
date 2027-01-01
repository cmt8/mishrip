//! D-143, CR 118.3, 118.8–9 and 601.2b–h.
//! See docs/rules-notes/d143-additional-choices.md.
use card_model::{Color, color_identity};
use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Exile, Graveyard, Hand};
use engine_core::{
    Agent, ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, player_view,
};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const NAME: &str = "Test Toll";
const BOLT: &str = "Name:Test Toll\nManaCost:G\nTypes:Instant\n\
    K:AlternateAdditionalCost:PayLife<3>:Discard<1/Card>\n\
    A:SP$ DealDamage | ValidTgts$ Player | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";

fn artifact(costs: &str) -> String {
    format!(
        "Name:{NAME}\nManaCost:G\nTypes:Artifact\nK:AlternateAdditionalCost:{costs}\nOracle:Text."
    )
}

fn setup(cards: &[&str], lands: &[&str], life: i32) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(cards, &[]),
        143,
    );
    for p in [P, Q] {
        sc.library(p, "Forest", 12);
    }
    sc.life(P, life);
    sc.turn(P, Step::PrecombatMain);
    sc.cards(P, Battlefield, lands);
    sc
}

fn from_hand(cards: &[&str], lands: &[&str], life: i32) -> Scenario {
    let mut sc = setup(cards, lands, life);
    sc.card(P, Hand, NAME);
    sc
}

fn mana(s: &Script) -> usize {
    s.events
        .iter()
        .map(|e| match e {
            Event::ManaPaid {
                player: P, mana, ..
            } => mana.len(),
            _ => 0,
        })
        .sum()
}

fn labels(s: &Script) -> Vec<String> {
    assert_eq!(s.kind(), ChoiceKind::ChooseAdditionalCost);
    let view = player_view(&s.st, P);
    s.options()
        .iter()
        .map(|o| harness::text::option_line(&view, o))
        .collect()
}

#[test]
fn announcement_precedes_targets_and_survives_save_load() {
    let mut sc = from_hand(&[BOLT], &["Forest"], 5);
    sc.card(P, Hand, "Island");
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    assert_eq!(labels(&s), ["Pay 3 life", "Discard a card"]);
    let hash = s.st.state_hash();
    assert!(engine_core::step(&mut s.st, Response::Pick(vec![2])).is_err());
    assert_eq!(s.st.state_hash(), hash);
    let mut saved = load_json(&save_json(&s.st)).unwrap();
    let step = engine_core::step(&mut saved, Response::Pick(vec![0])).unwrap();
    let start = s.events.len();
    s.respond(Response::Pick(vec![0]));
    assert_eq!(step.truth, s.events[start..]);
    assert_eq!(saved.state_hash(), s.st.state_hash());
    assert_eq!(s.kind(), ChoiceKind::ChooseTargets { slot: 0 });
    assert_eq!(s.st.player(P).life, 5);
    assert_eq!(mana(&s), 0);
    assert!(
        s.events
            .iter()
            .any(|e| matches!(e,Event::AdditionalCostChosen{object,cost}
        if *object == s.st.stack.last().unwrap().id && cost.life==3))
    );
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.target_player(Q).pay();
    assert_eq!(s.st.player(P).life, 2);
    assert_eq!(mana(&s), 1);
    assert!(s.find(P, Hand, "Island").is_some());
    s.pass_all();
    assert_eq!(s.st.player(Q).life, 38);
}

#[test]
fn no_discard_of_the_spell_and_no_unpayable_life_option() {
    let make = || from_hand(&[BOLT], &["Forest"], 2);
    assert!(!Script::new(make().build()).can_cast(NAME));
    let mut sc = make();
    let id = sc.card(P, Hand, "Island");
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    assert_eq!(s.kind(), ChoiceKind::ChooseTargets { slot: 0 });
    assert!(
        s.events
            .iter()
            .any(|e| matches!(e,Event::AdditionalCostChosen{cost,..} if cost.discard.is_some()))
    );
    s.target_player(Q).pay();
    assert_eq!(s.kind(), ChoiceKind::Discard);
    assert_eq!(s.options(), [OptionDesc::Card { card: id }]);
    s.respond(Response::Pick(vec![0]));
    assert!(s.find(P, Graveyard, "Island").is_some());
    assert_eq!(s.st.player(P).life, 2);
}

#[test]
fn one_of_three_payments_can_use_the_land_tapped_for_mana() {
    let card = artifact("Sac<1/Land>:Discard<1/Card>:PayLife<4>");
    let mut sc = from_hand(&[&card], &["Forest"], 5);
    sc.card(P, Hand, "Island");
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    assert_eq!(
        labels(&s),
        ["Sacrifice a land", "Discard a card", "Pay 4 life"]
    );
    s.respond(Response::Pick(vec![0])).pay();
    assert_eq!(s.kind(), ChoiceKind::Sacrifice);
    let land = s.find(P, Battlefield, "Forest").unwrap();
    assert!(s.st.object(land).tapped);
    assert_eq!(mana(&s), 0); // Mana was produced, payment is still pending.
    s.respond(Response::Pick(vec![0])).pass_all();
    assert_eq!(mana(&s), 1);
    assert!(s.find(P, Graveyard, "Forest").is_some());
    assert!(s.find(P, Battlefield, NAME).is_some());
    assert!(s.find(P, Hand, "Island").is_some());
    assert_eq!(s.st.player(P).life, 5);
}

#[test]
fn a_land_cannot_tap_for_mana_and_an_additional_tap() {
    let card = artifact("tapXType<1/Land>:1");
    let make = |lands: &[&str]| Script::new(from_hand(&[&card], lands, 5).build());
    assert!(!make(&["Forest"]).can_cast(NAME));
    let mut s = make(&["Forest", "Forest"]);
    s.cast(NAME);
    assert_eq!(labels(&s), ["Tap an untapped land you control", "Pay {1}"]);
    s.respond(Response::Pick(vec![0])).pay();
    assert_eq!(s.kind(), ChoiceKind::TapForCost);
    assert_eq!(s.options().len(), 1);
    s.respond(Response::Pick(vec![0]));
    assert_eq!(mana(&s), 1);
    assert!(
        s.st.zones
            .battlefield
            .iter()
            .all(|id| s.st.object(*id).tapped)
    );
}

#[test]
fn the_chosen_mana_adds_to_the_total_but_the_printed_cost_stays() {
    let card = artifact("ExileFromGrave<2/Card>:1 W");
    let make = |lands: &[&str]| Script::new(from_hand(&[&card], lands, 5).build());
    assert!(!make(&["Forest", "Forest", "Forest"]).can_cast(NAME));
    assert!(!make(&["Forest", "Plains"]).can_cast(NAME));
    let mut s = make(&["Forest", "Plains", "Forest"]);
    s.cast(NAME).pay();
    assert_eq!(mana(&s), 3);
    let id = s.st.stack.last().unwrap().id;
    assert_eq!(chars(&s.st, id).mana_value(), 1);
    assert_eq!(chars(&s.st, id).colors, [Color::Green]);
    assert_eq!(
        color_identity(s.st.catalog.get(s.st.object(id).card)),
        [Color::White, Color::Green]
    );
    let mut sc = from_hand(&[&card], &["Forest"], 5);
    sc.cards(P, Graveyard, &["Island", "Swamp"]);
    let mut s = Script::new(sc.build());
    s.cast(NAME).pay();
    assert_eq!(s.kind(), ChoiceKind::ExileFromGraveyard);
    s.respond(Response::Pick(vec![0, 1]));
    assert_eq!(mana(&s), 1);
    assert!(s.find(P, Exile, "Island").is_some());
    assert!(s.find(P, Exile, "Swamp").is_some());
}

#[test]
fn flashback_replaces_the_base_and_keeps_the_extra_payment() {
    let card = BOLT.replace("PayLife<3>:Discard<1/Card>", "PayLife<3>:1\nK:Flashback:U");
    let make = |lands: &[&str]| {
        let mut sc = setup(&[&card], lands, 2);
        sc.card(P, Graveyard, NAME);
        Script::new(sc.build())
    };
    assert!(!make(&["Island"]).can_cast_with(NAME));
    let mut s = make(&["Island", "Island"]);
    s.cast_with(NAME).target_player(Q).pay();
    assert_eq!(mana(&s), 2);
    s.pass_all();
    assert!(s.find(P, Exile, NAME).is_some());
    assert_eq!(s.st.player(Q).life, 38);
}

#[test]
fn casting_for_free_still_requires_payable_additions_after_reductions() {
    let free = "Name:Test Coupon\nManaCost:0\nTypes:Instant\n\
        A:SP$ Draw | NumCards$ 1 | SubAbility$ DBPlay | SpellDescription$ Text.\n\
        SVar:DBPlay:DB$ Play | Valid$ Card.nonLand+YouOwn | ValidSA$ Spell.cmcLE2 | ValidZone$ Hand | WithoutManaCost$ True | Amount$ 1 | Controller$ You | Optional$ True\nOracle:Text.";
    let discount = "Name:Test Sale\nManaCost:2\nTypes:Artifact\n\
        S:Mode$ ReduceCost | ValidCard$ Artifact | Type$ Spell | Activator$ You | Amount$ 1 | Description$ Text.\nOracle:Text.";
    let card = artifact("PayLife<5>:2");
    let make = |perms: &[&str]| {
        let mut sc = from_hand(&[free, discount, &card], perms, 4);
        sc.card(P, Hand, "Test Coupon");
        let mut s = Script::new(sc.build());
        s.cast("Test Coupon").pay().pass_all();
        s
    };
    let s = make(&["Island"]);
    assert!(!s.has(|_, o| matches!(o, OptionDesc::Card { .. })));
    let mut s = make(&["Island", "Test Sale"]);
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
    s.pick("cast", |_, o| matches!(o, OptionDesc::Card { .. }))
        .pay();
    assert_eq!(mana(&s), 1);
    s.pass_all();
    assert!(s.find(P, Battlefield, NAME).is_some());
}

#[test]
fn the_agent_can_spare_its_last_life() {
    let card = artifact("PayLife<3>:1");
    let mut s = Script::new(from_hand(&[&card], &["Forest", "Forest"], 3).build());
    s.cast(NAME);
    assert_eq!(labels(&s), ["Pay 3 life", "Pay {1}"]);
    let mut agent = ai::HeuristicAgent::new(1, s.st.catalog.clone());
    let r = agent.decide(&player_view(&s.st, P), s.decision());
    s.respond(r).pay();
    assert_eq!(mana(&s), 2);
    assert_eq!(s.st.player(P).life, 3);
}

#[test]
fn cr_701_68_the_discard_or_blight_choice_requires_an_eligible_payment() {
    let card = artifact("Discard<1/Card>:Blight<1>");
    let guard = "Name:Test Toll Guard\nManaCost:1\nTypes:Creature Knight\nPT:1/3\nOracle:";
    let blank = from_hand(&[&card, guard], &["Forest"], 5);
    assert!(!Script::new(blank.build()).can_cast(NAME));
    let mut sc = from_hand(&[&card, guard], &["Forest"], 5);
    let guard = sc.card(P, Battlefield, "Test Toll Guard");
    sc.card(P, Hand, "Island");
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    assert_eq!(labels(&s), ["Discard a card", "Blight 1"]);
    s.respond(Response::Pick(vec![1])).pay();
    assert_eq!(s.options(), [OptionDesc::Card { card: guard }]);
    s.respond(Response::Pick(vec![0]));
    assert_eq!(
        s.st.object(guard)
            .counters_of(card_model::CounterKind::MinusOne),
        1
    );
    assert!(s.find(P, Hand, "Island").is_some());
}

#[test]
fn unsupported_or_ambiguous_options_block_the_whole_spell() {
    for costs in [
        "1",
        "1:1",
        "1:",
        "1:X",
        "1:T",
        "1:0",
        "2:Sac<1/CARDNAME>",
        "Discard<1/Card>:Blight<X>",
    ] {
        assert!(!forge_test_blockers(&artifact(costs)).is_empty(), "{costs}");
    }
    for conflict in [
        BOLT.replace("A:SP$", "K:AlternateAdditionalCost:1:2\nA:SP$"),
        BOLT.replace("A:SP$", "K:Flashback:U Discard<1/Card>\nA:SP$"),
        BOLT.replace("DealDamage |", "DealDamage | Cost$ G PayLife<1> |"),
    ] {
        assert!(!forge_test_blockers(&conflict).is_empty(), "{conflict}");
    }
}
