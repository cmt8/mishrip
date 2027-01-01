//! D-139. CR 107.4f, 119.4, 119.8, 202.3g, 601.2b–h and 602.2b.
//! See docs/rules-notes/d139-phyrexian-mana.md.

use card_model::{Color, ManaCost, color_identity};
use engine_core::layers::chars;
use engine_core::mana::{ManaType, PhyrexianChoice};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Exile, Graveyard, Hand};
use engine_core::{ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const NAME: &str = "Test Vital Elf";

fn elf(cost: &str) -> String {
    format!("Name:{NAME}\nManaCost:{cost}\nTypes:Creature Elf\nPT:2/2\nOracle:Text.")
}

fn scenario(cards: &[&str], lands: &[&str], life: i32) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(cards, &[]),
        139,
    );
    for p in [P, Q] {
        sc.library(p, "Forest", 10);
    }
    sc.life(P, life);
    sc.turn(P, Step::PrecombatMain);
    sc.cards(P, Battlefield, lands);
    sc
}

fn offer(cost: &str, lands: &[&str], life: i32) -> Script {
    let mut sc = scenario(&[&elf(cost)], lands, life);
    sc.card(P, Hand, NAME);
    Script::new(sc.build())
}

fn splits(s: &Script) -> Vec<(Color, u32, u32)> {
    assert_eq!(s.kind(), ChoiceKind::ChoosePhyrexian);
    s.options()
        .iter()
        .map(|o| match o {
            OptionDesc::PhyrexianMana { choice } => (choice.color, choice.mana, choice.life),
            _ => panic!("unexpected option {o:?}"),
        })
        .collect()
}

fn choose(s: &mut Script, life: u32) {
    s.pick(
        "mana or life",
        |_, o| matches!(o, OptionDesc::PhyrexianMana { choice } if choice.life == life),
    );
}

fn payments(s: &Script) -> Vec<Vec<ManaType>> {
    s.events
        .iter()
        .filter_map(|e| match e {
            Event::ManaPaid {
                player: P, mana, ..
            } => Some(mana.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn printed_symbols_do_not_depend_on_the_payment() {
    let text = "{W/P}{U/P}{B/P}{R/P}{G/P}";
    let cost = ManaCost::parse(text).unwrap();
    assert_eq!(cost.to_text(), text);
    assert_eq!(cost.mana_value(), 5);
    assert_eq!(cost.devotion(&[Color::Black, Color::Red]), 2);
    for invalid in ["{P}", "{P/U}", "{X/P}", "{C/P}", "{G/G/P}", "{G/C/P}"] {
        assert!(ManaCost::parse(invalid).is_err(), "{invalid}");
    }
    let mut s = offer("WP UP BP RP GP", &[], 11);
    s.cast(NAME);
    assert_eq!(s.st.player(P).life, 1);
    assert!(payments(&s).is_empty());
    assert_eq!(s.kind(), ChoiceKind::Priority);
    let id = s.st.stack.last().unwrap().id;
    let c = chars(&s.st, id);
    assert_eq!(c.mana_value(), 5);
    assert_eq!(c.colors, Color::ALL);
    assert_eq!(
        color_identity(s.st.catalog.get(s.st.object(id).card)),
        Color::ALL
    );
    assert_eq!(c.mana_cost.unwrap(), cost);
    s.pass_all();
    let id = s.find(P, Battlefield, NAME).unwrap();
    assert_eq!(chars(&s.st, id).mana_value(), 5);
    assert_eq!(
        engine_core::layers::count_amount(
            &s.st,
            &card_model::Amount::Devotion(vec![Color::Blue]),
            id,
            P
        ),
        1
    );
}

#[test]
fn chose_after_x_before_targets_and_only_paid_after_targets() {
    let spell = "Name:Test Vital Bolt\nManaCost:X BP BP\nTypes:Instant\n\
        A:SP$ DealDamage | ValidTgts$ Player | NumDmg$ X | SpellDescription$ Text.\n\
        SVar:X:Count$xPaid\nOracle:Text.";
    let mut sc = scenario(&[spell], &["Swamp", "Swamp", "Forest"], 8);
    sc.card(P, Hand, "Test Vital Bolt");
    let mut s = Script::new(sc.build());
    s.cast("Test Vital Bolt");
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 3 });
    s.x(1);
    assert_eq!(
        splits(&s),
        [
            (Color::Black, 2, 0),
            (Color::Black, 1, 2),
            (Color::Black, 0, 4)
        ]
    );
    let before = s.st.state_hash();
    assert!(engine_core::step(&mut s.st, Response::Pick(vec![3])).is_err());
    assert_eq!(before, s.st.state_hash());
    let mut saved = load_json(&save_json(&s.st)).unwrap();
    let step = engine_core::step(&mut saved, Response::Pick(vec![1])).unwrap();
    let start = s.events.len();
    choose(&mut s, 2);
    assert_eq!(step.truth, s.events[start..]);
    assert_eq!(saved.state_hash(), s.st.state_hash());
    assert_eq!(s.kind(), ChoiceKind::ChooseTargets { slot: 0 });
    assert_eq!(s.st.player(P).life, 8);
    assert!(payments(&s).is_empty());
    let id = s.st.stack.last().unwrap().id;
    assert!(s.events.iter().any(|e| matches!(e,
        Event::PhyrexianChosen { object, choices } if *object == id && choices ==
          &[PhyrexianChoice { color:Color::Black, mana:1, life:2 }]
    )));
    s.target_player(Q).pay();
    assert_eq!(s.st.player(P).life, 6);
    assert_eq!(payments(&s).len(), 1);
    assert_eq!(payments(&s)[0].len(), 2);
    assert!(payments(&s)[0].contains(&ManaType::Black));
    s.pass_all();
    assert_eq!(s.st.player(Q).life, 39);
}

#[test]
fn each_color_reserves_life_for_the_remaining_symbols() {
    let mut s = offer("UP BP", &["Island", "Swamp"], 3);
    s.cast(NAME);
    assert_eq!(splits(&s), [(Color::Blue, 1, 0), (Color::Blue, 0, 2)]);
    choose(&mut s, 2);
    // No second prompt. The black symbol must be paid with mana.
    s.pay();
    assert_eq!(payments(&s), [vec![ManaType::Black]]);
    assert_eq!(s.st.player(P).life, 1);
    let mut s = offer("UP BP", &["Island", "Swamp"], 5);
    s.cast(NAME);
    choose(&mut s, 2);
    assert_eq!(splits(&s), [(Color::Black, 1, 0), (Color::Black, 0, 2)]);
    choose(&mut s, 2);
    assert_eq!(s.st.player(P).life, 1);
    assert!(payments(&s).is_empty());
}

#[test]
fn hybrid_mana_can_use_a_color_saved_by_paying_life() {
    let mut s = offer("WU WP", &["Plains", "Island"], 3);
    s.cast(NAME);
    assert_eq!(s.kind(), ChoiceKind::ChooseHybrid);
    assert_eq!(s.options().len(), 2);
    s.pick("white", |_, o| {
        matches!(o,
            OptionDesc::HybridMana { choice } if choice.units().eq([ManaType::White])
        )
    })
    .pay();
    assert_eq!(s.st.player(P).life, 1);
    assert_eq!(payments(&s), [vec![ManaType::White]]);
    let mut s = offer("WU WP", &["Plains", "Island"], 1);
    s.cast(NAME).pay();
    assert_eq!(s.st.player(P).life, 1);
    assert_eq!(payments(&s), [vec![ManaType::White, ManaType::Blue]]);
}

// CR 119.4 permits paying one's final life. CR 119.8 bars any life payment.
#[test]
fn life_must_be_available_and_payable() {
    assert!(!offer("GP", &["Island"], 1).can_cast(NAME));
    assert!(offer("GP", &[], 2).can_cast(NAME));
    let lock = "Name:Test Vital Lock\nManaCost:1\nTypes:Artifact\n\
        S:Mode$ CantChangeLife | ValidPlayer$ You | Description$ Text.\nOracle:Text.";
    for lands in [&[][..], &["Forest"][..]] {
        let mut sc = scenario(&[&elf("GP"), lock], lands, 19);
        sc.card(P, Battlefield, "Test Vital Lock");
        sc.card(P, Hand, NAME);
        let mut s = Script::new(sc.build());
        if lands.is_empty() {
            assert!(!s.can_cast(NAME));
        } else {
            s.cast(NAME).pay();
            assert_eq!(payments(&s), [vec![ManaType::Green]]);
            assert_eq!(s.st.player(P).life, 19);
        }
    }
}

#[test]
fn extra_life_and_mana_abilities_draw_on_the_same_resource() {
    let rock = "Name:Test Vital Rock\nManaCost:1\nTypes:Artifact\n\
        A:AB$ Mana | Cost$ T PayLife<1> | Produced$ R | SpellDescription$ Text.\nOracle:Text.";
    let spell = "Name:Test Vital Study\nManaCost:R UP\nTypes:Sorcery\n\
        A:SP$ Draw | Cost$ R UP PayLife<2> | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
    let build = |life| {
        let mut sc = scenario(&[rock, spell], &[], life);
        sc.card(P, Battlefield, "Test Vital Rock");
        sc.card(P, Hand, "Test Vital Study");
        Script::new(sc.build())
    };
    assert!(!build(4).can_cast("Test Vital Study"));
    let mut s = build(6);
    s.cast("Test Vital Study").pay();
    assert_eq!(s.st.player(P).life, 1);
    assert_eq!(payments(&s), [vec![ManaType::Red]]);
}

#[test]
fn activation_reserves_the_source_and_keeps_color_identity() {
    let rock = "Name:Test Vital Seal\nManaCost:1\nTypes:Artifact\n\
        A:AB$ Mana | Cost$ T | Produced$ R | SpellDescription$ Text.\n\
        A:AB$ Draw | Cost$ RP T | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scenario(&[rock], &[], 4);
    let id = sc.card(P, Battlefield, "Test Vital Seal");
    let mut s = Script::new(sc.build());
    assert_eq!(
        color_identity(s.st.catalog.get(s.st.object(id).card)),
        [Color::Red]
    );
    s.activate("Test Vital Seal");
    assert!(s.st.object(id).tapped);
    assert_eq!(s.st.player(P).life, 2);
    s.pass_all();
    assert_eq!(s.st.zones.hands[P.index()].len(), 1);
}

#[test]
fn an_alternative_cost_replaces_the_printed_symbols() {
    let spell = "Name:Test Vital Memory\nManaCost:BP BP\nTypes:Sorcery\nK:Flashback:GP\n\
        A:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scenario(&[spell], &["Forest"], 3);
    sc.card(P, Graveyard, "Test Vital Memory");
    let mut s = Script::new(sc.build());
    s.cast_with("Test Vital Memory");
    assert_eq!(splits(&s), [(Color::Green, 1, 0), (Color::Green, 0, 2)]);
    choose(&mut s, 2);
    assert_eq!(s.st.player(P).life, 1);
    s.pass_all();
    assert!(s.find(P, Exile, "Test Vital Memory").is_some());
}

#[test]
fn optional_payment_on_resolution() {
    let gift = "Name:Test Vital Gift\nManaCost:0\nTypes:Artifact\n\
        T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ TrigDraw | TriggerDescription$ Text.\n\
        SVar:TrigDraw:AB$ Draw | Cost$ UP | Defined$ You | NumCards$ 1\nOracle:Text.";
    let mut sc = scenario(&[gift], &["Island"], 3);
    sc.card(P, Hand, "Test Vital Gift");
    let mut s = Script::new(sc.build());
    s.cast("Test Vital Gift").pass_all().pass_all();
    assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
    s.pick("pay", |_, o| *o == OptionDesc::Accept);
    assert_eq!(splits(&s), [(Color::Blue, 1, 0), (Color::Blue, 0, 2)]);
    choose(&mut s, 2);
    assert_eq!(s.st.player(P).life, 1);
    assert_eq!(s.st.zones.hands[P.index()].len(), 1);
    assert!(
        !s.events
            .iter()
            .any(|e| matches!(e, Event::PhyrexianChosen { .. }))
    );
}

#[test]
fn unsupported_mana_ability_costs_remain_blocked() {
    let bad = "Name:Test Vital Source\nManaCost:1\nTypes:Artifact\n\
        A:AB$ Mana | Cost$ T GP | Produced$ G | Amount$ 2 | SpellDescription$ Text.\nOracle:Text.";
    assert_eq!(forge_test_blockers(bad), ["Mana:cost Phyrexian"]);
}

#[test]
fn the_client_can_show_the_split_and_the_agent_can_spare_life() {
    use engine_core::{Agent, player_view};
    let mut s = offer("GP GP", &["Forest"], 4);
    s.cast(NAME);
    let view = player_view(&s.st, P);
    let labels: Vec<_> = s
        .options()
        .iter()
        .map(|o| harness::text::option_line(&view, o))
        .collect();
    assert_eq!(
        labels,
        ["{G} and 2 life for {G/P}{G/P}", "4 life for {G/P}{G/P}"]
    );
    let mut ai = ai::HeuristicAgent::new(1, s.st.catalog.clone());
    let response = ai.decide(&view, s.decision());
    s.respond(response).pay();
    assert_eq!(s.st.player(P).life, 2);
    assert_eq!(payments(&s), [vec![ManaType::Green]]);
}
