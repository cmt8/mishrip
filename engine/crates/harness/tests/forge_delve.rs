//! CR 601.2, 702.66. See docs/rules-notes/d159-delve.md.
use engine_core::mana::ManaType::{Blue, Colorless, Green};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Exile, Graveyard, Hand};
use engine_core::{ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const GIFT: &str = "Test Ancient Gift";
const CRAB: &str = "Name:Test River Crab\nManaCost:U\nTypes:Creature Crab\nPT:1/1\nOracle:";
const VIAL: &str = "Name:Test Glass Vial\nManaCost:1\nTypes:Artifact\n\
    A:AB$ Mana | Cost$ T Sac<1/CARDNAME> | Produced$ U | SpellDescription$ Text.\nOracle:Text.";

fn gift(cost: &str, other: &str) -> String {
    format!(
        "Name:{GIFT}\nManaCost:{cost}\nTypes:Instant\nK:Delve\n{other}\n\
        A:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text."
    )
}

fn scene(cards: &[&str], lands: &[&str], grave: &[&str]) -> Scenario {
    let mut defs = vec![CRAB, VIAL];
    defs.extend_from_slice(cards);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&defs, &[]),
        159,
    );
    for p in [P, Q] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(P, Battlefield, lands);
    sc.cards(P, Graveyard, grave);
    sc.turn(P, Step::PrecombatMain);
    sc
}

#[test]
fn cr_702_66_only_your_cards_and_only_generic_mana() {
    for (cost, lands, eligible, ok) in [
        ("2 U", vec!["Island"], 1, false),
        ("2 U", vec!["Island"], 2, true),
        ("2 U", vec!["Forest"], 3, false),
        ("1 C", vec!["Island"], 2, false),
        ("1 C", vec![], 2, false),
    ] {
        let mut sc = scene(&[&gift(cost, "")], &lands, &vec!["Island"; eligible]);
        sc.cards(Q, Graveyard, &["Forest"; 4]);
        sc.card(P, Hand, GIFT);
        assert_eq!(Script::new(sc.build()).can_cast(GIFT), ok, "{cost}");
    }
}

#[test]
fn cr_601_2h_only_legal_choices_replay_and_exile_before_cast() {
    let mut sc = scene(
        &[&gift("2 U", "")],
        &["Island"],
        &["Forest", "Island", "Test River Crab"],
    );
    sc.cards(Q, Graveyard, &["Mountain"; 2]);
    sc.card(P, Hand, GIFT);
    let mut s = Script::new(sc.build());
    s.cast(GIFT).pay();
    assert_eq!(s.kind(), ChoiceKind::Delve);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 2, max: 2 });
    assert_eq!(s.options().len(), 3);
    assert!(
        s.options()
            .iter()
            .all(|o| matches!(o,OptionDesc::Card{card} if s.st.object(*card).owner==P))
    );
    let before = s.st.state_hash();
    for invalid in [vec![1], vec![0, 0], vec![1, 3], vec![0, 1, 2]] {
        assert!(engine_core::step(&mut s.st, Response::Pick(invalid)).is_err());
        assert_eq!(s.st.state_hash(), before);
    }
    let mut saved = load_json(&save_json(&s.st)).unwrap();
    let pick = Response::Pick(vec![0, 2]);
    let events = engine_core::step(&mut saved, pick.clone()).unwrap().truth;
    let i = s.events.len();
    s.respond(pick);
    assert_eq!(s.st.state_hash(), saved.state_hash());
    assert_eq!(events, s.events[i..]);
    let cast = events
        .iter()
        .position(|e| matches!(e, Event::SpellCast { .. }))
        .unwrap();
    assert_eq!(
        events[..cast]
            .iter()
            .filter(|e| matches!(
                e,
                Event::ZoneChange {
                    from: Graveyard,
                    to: Exile,
                    ..
                }
            ))
            .count(),
        2
    );
    assert!(s.find(P, Graveyard, "Island").is_some());
    assert!(s.find(P, Exile, "Test River Crab").is_some());
    s.pass_all();
    assert_eq!(s.st.player(P).life, 42);
}

#[test]
fn cr_601_2g_keep_making_mana_or_finish_with_delve() {
    for tap in [false, true] {
        let mut sc = scene(&[&gift("2 U", "")], &["Island", "Forest"], &["Island"; 2]);
        sc.card(P, Hand, GIFT);
        let mut s = Script::new(sc.build());
        s.cast(GIFT).tap("Island", Blue);
        assert!(s.has(|_, o| matches!(o, OptionDesc::FinishWithDelve)));
        if tap {
            s.tap("Forest", Green);
        } else {
            s.pick("delve", |_, o| matches!(o, OptionDesc::FinishWithDelve));
        }
        let n = if tap { 1 } else { 2 };
        assert_eq!(s.kind(), ChoiceKind::Delve);
        assert_eq!(s.decision().prim, Primitive::PickN { min: n, max: 2 });
        s.respond(Response::Pick((0..n).collect())).pass_all();
        assert_eq!(s.st.player(P).life, 42);
        assert_eq!(s.st.zones.list(Graveyard, P).len(), 3 - n);
    }
}

#[test]
fn cr_702_66b_optional_with_mana_in_pool_after_cost_reductions() {
    let discount = "S:Mode$ ReduceCost | ValidCard$ Card.Self | Type$ Spell | EffectZone$ All | Amount$ 1 | IsPresent$ Land.YouCtrl";
    for n in [0, 1] {
        let mut sc = scene(
            &[&gift("2 U", discount)],
            &["Island", "Forest"],
            &["Island"; 4],
        );
        sc.card(P, Hand, GIFT);
        let mut s = Script::new(sc.build());
        s.tap("Island", Blue).tap("Forest", Green).cast(GIFT);
        assert_eq!(s.kind(), ChoiceKind::Delve);
        assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
        s.respond(Response::Pick((0..n).collect()));
        assert_eq!(s.st.player(P).mana_pool.total(), n as u32);
        s.pass_all();
        assert_eq!(s.st.player(P).life, 42);
    }
}

#[test]
fn cr_601_2b_x_and_target_declared_before_delve() {
    let spell = "Name:Test Ancient Gift\nManaCost:X U\nTypes:Instant\nK:Delve\n\
        A:SP$ DealDamage | ValidTgts$ Player | NumDmg$ X | SpellDescription$ Text.\n\
        SVar:X:Count$xPaid\nOracle:Text.";
    let mut sc = scene(&[spell], &["Island"], &["Forest"; 3]);
    sc.card(P, Hand, GIFT);
    let mut s = Script::new(sc.build());
    s.cast(GIFT);
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 3 });
    s.x(3).target_player(Q).pay();
    assert_eq!(s.kind(), ChoiceKind::Delve);
    s.respond(Response::Pick(vec![0, 1, 2]));
    assert_eq!(s.st.stack.last().unwrap().x, 3);
    s.pass_all();
    assert_eq!(s.st.player(Q).life, 37);
}

#[test]
fn cr_601_2a_spell_cast_from_the_graveyard_cannot_pay_for_itself() {
    for enough in [false, true] {
        let mut sc = scene(&[&gift("U", "K:Flashback:1 U")], &["Island"], &[GIFT]);
        if enough {
            sc.card(P, Graveyard, "Test River Crab");
        }
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast_with(GIFT), enough);
        if enough {
            s.cast_with(GIFT).pay();
            assert_eq!(s.options().len(), 1);
            s.respond(Response::Pick(vec![0])).pass_all();
            assert!(s.find(P, Exile, GIFT).is_some());
            assert!(s.find(P, Exile, "Test River Crab").is_some());
        }
    }
}

#[test]
fn cr_605_3b_a_sacrifice_for_mana_can_supply_a_card_to_delve() {
    let mut sc = scene(&[&gift("1 U", "")], &["Test Glass Vial"], &[]);
    sc.card(P, Hand, GIFT);
    let mut s = Script::new(sc.build());
    s.cast(GIFT).tap("Test Glass Vial", Blue);
    assert_eq!(s.kind(), ChoiceKind::Delve);
    assert!(s.find(P, Graveyard, "Test Glass Vial").is_some());
    s.respond(Response::Pick(vec![0])).pass_all();
    assert!(s.find(P, Exile, "Test Glass Vial").is_some());
}

#[test]
fn cr_601_2g_altar_and_sacrificed_creature_pay_separate_parts() {
    let altar = "Name:Test Brass Gate\nManaCost:2\nTypes:Artifact\n\
        A:AB$ Mana | Cost$ Sac<1/Creature> | Produced$ C | Amount$ 1 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scene(
        &[&gift("1 C", ""), altar],
        &["Test Brass Gate", "Test River Crab"],
        &[],
    );
    sc.card(P, Hand, GIFT);
    let mut s = Script::new(sc.build());
    s.cast(GIFT).tap("Test Brass Gate", Colorless);
    if s.kind() == ChoiceKind::Sacrifice {
        s.respond(Response::Pick(vec![0]));
    }
    assert_eq!(s.kind(), ChoiceKind::Delve);
    s.respond(Response::Pick(vec![0])).pass_all();
    assert!(s.find(P, Exile, "Test River Crab").is_some());
}

#[test]
fn unsupported_delve_references_and_competing_graveyard_payments_stay_blocked() {
    let script = gift("2 U", "");
    for card in [
        script.replace("K:Delve", "K:Delve:2"),
        script.replace(
            "LifeAmount$ 2",
            "LifeAmount$ N\nSVar:N:Count$ValidExile Card.ExiledWithSource",
        ),
        script.replace(
            "LifeAmount$ 2",
            "Cost$ 2 U ExileFromGrave<1/Card> | LifeAmount$ 2",
        ),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}

#[test]
fn cr_614_1a_never_rely_on_a_sacrifice_that_would_be_exiled() {
    let mut sc = scene(
        &[&gift("1 U", "")],
        &["Test Glass Vial", "Test Exiler"],
        &[],
    );
    sc.card(P, Hand, GIFT);
    assert!(!Script::new(sc.build()).can_cast(GIFT));
}

#[test]
fn cr_111_6_only_the_card_in_a_mixed_sacrifice_choice_can_fund_delve() {
    let altar = "Name:Test Brass Gate\nManaCost:2\nTypes:Artifact\n\
        A:AB$ Mana | Cost$ T Sac<1/Creature> | Produced$ C | Amount$ 1 | SpellDescription$ Text.\nOracle:Text.";
    for extra in [false, true] {
        let mut sc = scene(
            &[&gift("1 C", ""), altar],
            &["Test Brass Gate", "Test Soldier"],
            &[],
        );
        let card = extra.then(|| sc.card(P, Battlefield, "Test River Crab"));
        sc.card(P, Hand, GIFT);
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast(GIFT), extra);
        if let Some(card) = card {
            s.cast(GIFT).tap("Test Brass Gate", Colorless);
            assert_eq!(s.kind(), ChoiceKind::Sacrifice);
            assert_eq!(s.options(), &[OptionDesc::Card { card }]);
            s.respond(Response::Pick(vec![0]));
            assert_eq!(s.kind(), ChoiceKind::Delve);
            s.respond(Response::Pick(vec![0])).pass_all();
            assert!(s.find(P, Exile, "Test River Crab").is_some());
        }
    }
}

#[test]
fn cr_702_66a_no_delve_to_pay_an_activated_mana_ability() {
    let filter = "Name:Test Blue Filter\nManaCost:2\nTypes:Artifact\n\
        A:AB$ Mana | Cost$ 1 T | Produced$ U | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scene(
        &[&gift("1 U", ""), filter],
        &["Test Blue Filter"],
        &["Forest"; 3],
    );
    sc.card(P, Hand, GIFT);
    assert!(!Script::new(sc.build()).can_cast(GIFT));
}

#[test]
fn cr_603_10a_graveyard_departures_use_a_single_payment_batch() {
    let look = "Name:Test Departure Bell\nManaCost:1\nTypes:Artifact\n\
        T:Mode$ ChangesZoneAll | ValidCards$ Creature.YouOwn | Origin$ Graveyard | Destination$ Any | TriggerZones$ Battlefield | Execute$ Cheer | TriggerDescription$ Text.\n\
        SVar:Cheer:DB$ GainLife | LifeAmount$ 4\nOracle:Whenever one or more creature cards leave your graveyard, gain 4 life.";
    let mut sc = scene(
        &[&gift("2 U", ""), look],
        &["Island", "Test Departure Bell"],
        &["Test River Crab"; 2],
    );
    sc.card(P, Hand, GIFT);
    let mut s = Script::new(sc.build());
    s.cast(GIFT).pay().respond(Response::Pick(vec![0, 1]));
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all();
    assert_eq!(s.st.player(P).life, 44);
    s.pass_all();
    assert_eq!(s.st.player(P).life, 46);
}

// D-1545. Count only the instant and sorcery cards used to pay this spell.
const DRAGON_NAME: &str = "Test Cloud Dragon";
const DRAGON:&str="Name:Test Cloud Dragon
ManaCost:3 U
Types:Creature Dragon
PT:3/3
K:Delve
K:etbCounter:P1P1:X:no Condition:Text.
SVar:X:Count$ValidExile Instant.ExiledWithSource,Sorcery.ExiledWithSource
T:Mode$ ChangesZone | ValidCard$ Instant.YouOwn,Sorcery.YouOwn | Origin$ Graveyard | Destination$ Any | TriggerZones$ Battlefield | Execute$ Grow | TriggerDescription$ Text.
SVar:Grow:DB$ PutCounter | CounterType$ P1P1 | CounterNum$ 1
Oracle:Text.";
const BREEZE: &str =
    "Name:Test Breeze\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1\nOracle:Text.";
const SPLIT: &str = "Name:Test Mist\nManaCost:1\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1\nAlternateMode:Split\nOracle:Text.\n\nALTERNATE\n\nName:Test Snow\nManaCost:2\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 2\nOracle:Text.";
const BOTH: &str = "Test Mist // Test Snow";
const EXTRA:&str="Name:Test Cloud Cell
ManaCost:0
Types:Enchantment
R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Creature.YouCtrl+inZoneBattlefield | ValidCounterType$ P1P1 | ReplaceWith$ Extra | Description$ Text.
SVar:Extra:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ N
SVar:N:ReplaceCount$CounterNum/Twice
Oracle:Text.";
fn dragon(double: bool) -> Script {
    assert!(
        forge_test_blockers(DRAGON).is_empty(),
        "{:?}",
        forge_test_blockers(DRAGON)
    );
    let mut sc = scene(
        &[DRAGON, BREEZE, SPLIT, EXTRA],
        &["Island"],
        &["Test Breeze", BOTH, "Test River Crab"],
    );
    if double {
        sc.card(P, Battlefield, "Test Cloud Cell");
    }
    sc.card(P, Exile, "Test Breeze");
    sc.card(P, Hand, DRAGON_NAME);
    let mut s = Script::new(sc.build());
    let text =
        card_model::describe::rules_text(s.st.card_def(s.find(P, Hand, DRAGON_NAME).unwrap()))
            .join(" ");
    assert!(
        text.contains("instant and sorcery card exiled with it"),
        "{text}"
    );
    s.cast(DRAGON_NAME).pay();
    if s.kind() == ChoiceKind::Delve {
        s.respond(Response::Pick(vec![0, 1, 2]));
    }
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.zones.exile.len(), 4);
    s
}
#[test]
fn delve_counts_split_cards_once_and_applies_entry_counter_replacements() {
    for (double, n) in [(false, 2), (true, 4)] {
        let mut s = dragon(double);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            let id = g.find(P, Battlefield, DRAGON_NAME).unwrap();
            assert_eq!(
                g.st.object(id)
                    .counters_of(card_model::CounterKind::PlusOne),
                n
            );
            assert!(g.st.stack.is_empty());
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn earlier_exiles_and_ordinary_mana_do_not_supply_delve_counters() {
    let mut sc = scene(&[DRAGON, BREEZE], &["Island"; 4], &[]);
    sc.card(P, Hand, DRAGON_NAME);
    sc.card(P, Exile, "Test Breeze");
    let mut s = Script::new(sc.build());
    s.cast(DRAGON_NAME).pay().pass_all();
    let id = s.find(P, Battlefield, DRAGON_NAME).unwrap();
    assert_eq!(
        s.st.object(id)
            .counters_of(card_model::CounterKind::PlusOne),
        0
    );
}
#[test]
fn an_existing_dragon_observes_another_spells_delve() {
    let mut sc = scene(
        &[DRAGON, BREEZE, &gift("2 U", "")],
        &["Island"],
        &["Test Breeze", "Forest"],
    );
    let id = sc.card(P, Battlefield, DRAGON_NAME);
    sc.card(P, Hand, GIFT);
    let mut s = Script::new(sc.build());
    s.cast(GIFT).pay();
    if s.kind() == ChoiceKind::Delve {
        s.respond(Response::Pick(vec![0, 1]));
    }
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all();
    assert_eq!(
        s.st.object(id)
            .counters_of(card_model::CounterKind::PlusOne),
        1
    );
    assert_eq!(s.st.stack.len(), 1);
}
#[test]
fn unrelated_exile_counts_and_counter_kinds_stay_blocked() {
    for bad in [
        DRAGON.replace("K:Delve\n", ""),
        DRAGON.replace("etbCounter:P1P1", "etbCounter:M1M1"),
        DRAGON.replace("Instant.ExiledWithSource,", ""),
        DRAGON.replace("Sorcery.ExiledWithSource", "Sorcery.YouOwn"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
