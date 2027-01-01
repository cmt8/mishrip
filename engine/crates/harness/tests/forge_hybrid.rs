//! D-124 — hybrid mana. Rules in docs/rules-notes/d124-hybrid-mana.md.

use card_model::{Amount, Color, ManaCost, color_identity};
use engine_core::layers::{chars, count_amount};
use engine_core::mana::{ManaRequirement, ManaType, mask_of};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
use ManaType::{Blue as U, Green as G, Red as R, White as W};

fn creature(cost: &str) -> String {
    format!("Name:Test Prism Elf\nManaCost:{cost}\nTypes:Creature Elf\nPT:2/2\nOracle:Text.")
}

fn scenario(cards: &[&str], lands: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(cards, &[]),
        123,
    );
    for p in [P, Q] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(P, Step::PrecombatMain);
    sc.cards(P, Zone::Battlefield, lands);
    sc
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

// CR 107.4e, 202.3f, 601.2h. Every symbol has to be paid separately.
// A split forced by available mana needs no additional question.
#[test]
fn a_forced_split_is_paid_in_full() {
    let elf = creature("WU WU");
    for (lands, payment) in [
        (["Plains", "Plains"], vec![W, W]),
        (["Island", "Island"], vec![U, U]),
        (["Island", "Plains"], vec![W, U]),
    ] {
        let mut sc = scenario(&[&elf], &lands);
        sc.card(P, Zone::Hand, "Test Prism Elf");
        let mut s = Script::new(sc.build());
        s.cast("Test Prism Elf").pay();
        assert_eq!(payments(&s), [payment]);
        let id = s.st.stack.last().unwrap().id;
        let c = chars(&s.st, id);
        assert_eq!(c.colors, [Color::White, Color::Blue]);
        assert_eq!(c.mana_value(), 2);
        assert_eq!(c.mana_cost.unwrap().to_text(), "{W/U}{W/U}");
        assert!(s.st.player(P).mana_pool.is_empty());
    }
    for lands in [
        &["Plains"][..],
        &["Forest", "Island"],
        &["Forest", "Forest"],
    ] {
        let mut sc = scenario(&[&elf], lands);
        sc.card(P, Zone::Hand, "Test Prism Elf");
        let s = Script::new(sc.build());
        assert!(!s.can_cast("Test Prism Elf"));
    }
}

// CR 700.5, 903.4. Both halves contribute to identity. For devotion to both,
// a hybrid pip counts once. Exercise the layer walk AND the one-shot evaluator.
#[test]
fn colors_identity_and_devotion_see_the_printed_symbols() {
    let elf = creature("WU WU R");
    let witness = "Name:Test Devoted Scout\nManaCost:1\nTypes:Creature Scout\nPT:1/1\n\
        S:Mode$ Continuous | AffectedDefined$ Self | AddPower$ X | AddToughness$ Y | Description$ Text.\n\
        SVar:X:Count$Devotion.White\nSVar:Y:Count$DevotionDual.White.Blue\nOracle:Text.";
    let mut sc = scenario(&[&elf, witness], &[]);
    let id = sc.card(P, Zone::Battlefield, "Test Prism Elf");
    sc.card(Q, Zone::Battlefield, "Test Prism Elf");
    let observer = sc.card(P, Zone::Battlefield, "Test Devoted Scout");
    let st = sc.build();
    let d = st.catalog.get(st.object(id).card);
    assert_eq!(color_identity(d), [Color::White, Color::Blue, Color::Red]);
    let devotion = |colors| count_amount(&st, &Amount::Devotion(colors), observer, P);
    assert_eq!(devotion(vec![Color::Blue]), 2);
    assert_eq!(devotion(vec![Color::White, Color::Blue]), 2);
    assert_eq!(devotion(vec![Color::Red, Color::Blue]), 3);
    assert_eq!(devotion(vec![Color::Black]), 0);
    let c = chars(&st, observer);
    assert_eq!((c.power, c.toughness), (Some(3), Some(3)));
}

// CR 107.4e, 601.2g. A flexible source may have to give up the color it
// initially matched. Neither a pool unit nor a mana source can pay twice.
#[test]
fn feasibility_reserves_colored_and_generic_mana() {
    let req = ManaRequirement::from_cost(&ManaCost::parse("{1}{W}{W/U}{U/R}").unwrap(), 0);
    let mut pool = engine_core::mana::ManaPool::default();
    pool.add(W, 1);
    assert!(!req.feasible(&pool, &[mask_of(&[U, R]), mask_of(&[G])]));
    assert!(!req.feasible(&pool, &[mask_of(&[U, R]), mask_of(&[G]), mask_of(&[G])]));
    assert!(req.feasible(&pool, &[mask_of(&[U, R]), mask_of(&[U]), mask_of(&[G])]));
    pool.add(U, 1);
    pool.add(G, 1);
    assert!(req.feasible(&pool, &[mask_of(&[W])]));
    assert!(!req.payable_from(&pool));
    pool.add(R, 1);
    assert!(req.payable_from(&pool));
}

#[test]
fn other_symbols_stay_blocked() {
    for bad in ["2Z", "2/U/W", "PW", "WWP", "WCP", "CC", "WW", "ZZ", "S"] {
        assert!(forge_test_blockers(&creature(bad)).contains(&format!("mana:{bad}")));
    }
}

fn splits(s: &Script) -> Vec<Vec<ManaType>> {
    assert_eq!(s.kind(), ChoiceKind::ChooseHybrid);
    s.options()
        .iter()
        .map(|o| {
            let OptionDesc::HybridMana { choice } = o else {
                panic!("unexpected {o:?}")
            };
            choice.units().collect()
        })
        .collect()
}

fn choose(s: &mut Script, mana: &[ManaType]) {
    let i = splits(s)
        .iter()
        .position(|p| p == mana)
        .expect("payable split");
    s.respond(Response::Pick(vec![i]));
}

// CR 601.2b–c, 601.2h. {W/U}{W/U} has three nonhybrid equivalents, not
// four. The choice is public before targets and can't change as mana is paid.
#[test]
fn announced_after_x_before_targets_and_paid_as_announced() {
    let spell = "Name:Test Prism Flash\nManaCost:X WU WU\nTypes:Instant\n\
        A:SP$ DealDamage | ValidTgts$ Player | NumDmg$ X | SpellDescription$ Text.\n\
        SVar:X:Count$xPaid\nOracle:Text.";
    let mut sc = scenario(&[spell], &["Plains", "Plains", "Island", "Island"]);
    sc.card(P, Zone::Hand, "Test Prism Flash");
    let mut s = Script::new(sc.build());
    s.cast("Test Prism Flash");
    assert_eq!(s.kind(), ChoiceKind::ChooseX);
    assert_eq!(
        s.decision().prim,
        engine_core::Primitive::PickNumber { min: 0, max: 2 }
    );
    s.x(1);
    assert_eq!(splits(&s), [vec![W, W], vec![W, U], vec![U, U]]);
    let hash = s.st.state_hash();
    assert!(engine_core::step(&mut s.st, Response::Pick(vec![3])).is_err());
    assert_eq!(hash, s.st.state_hash());
    choose(&mut s, &[U, U]);
    assert_eq!(s.kind(), ChoiceKind::ChooseTargets { slot: 0 });
    let spell_id = s.st.stack.last().unwrap().id;
    assert!(s.events.iter().any(|e| matches!(e,
        Event::HybridChosen { object, choices } if *object==spell_id && choices.len()==1 && choices[0].units().eq([U,U])
    )));
    assert!(payments(&s).is_empty());
    s.target_player(Q).pay();
    assert_eq!(payments(&s), [vec![W, U, U]]);
    s.pass_all();
    assert_eq!(s.st.player(Q).life, 39);
}

// CR 601.2b, 601.2g. A source that produces two mana of any ONE color
// leaves a gap in the set of feasible splits.
#[test]
fn a_single_color_source_does_not_offer_a_mixed_split() {
    let elf = creature("WU WU");
    let spring = "Name:Test Prism Spring\nManaCost:no cost\nTypes:Land\n\
        A:AB$ Mana | Cost$ T | Produced$ Any | Amount$ 2 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scenario(&[&elf, spring], &["Test Prism Spring"]);
    sc.card(P, Zone::Hand, "Test Prism Elf");
    let mut s = Script::new(sc.build());
    s.cast("Test Prism Elf");
    assert_eq!(splits(&s), [vec![W, W], vec![U, U]]);
    choose(&mut s, &[W, W]);
    s.pay();
    assert_eq!(payments(&s), [vec![W, W]]);
}

// CR 601.2b. Paying white for the first pair must still leave red or blue for
// the other pair. Save/load after the first announcement keeps its restriction.
#[test]
fn distinct_pairs_resume_mid_announcement_and_reserve_each_other() {
    let elf = creature("WU UR");
    let mut sc = scenario(&[&elf], &["Plains", "Island", "Mountain"]);
    sc.card(P, Zone::Hand, "Test Prism Elf");
    let mut s = Script::new(sc.build());
    s.cast("Test Prism Elf");
    assert_eq!(splits(&s), [vec![W], vec![U]]);
    let mut other = Script {
        st: s.st.clone(),
        events: vec![],
        next: s.next.clone(),
        answered: vec![],
    };
    choose(&mut s, &[W]);
    assert_eq!(splits(&s), [vec![U], vec![R]]);
    let mut loaded = load_json(&save_json(&s.st)).unwrap();
    let mut cloned = s.st.clone();
    assert_eq!(s.st.state_hash(), loaded.state_hash());
    while s.kind() != ChoiceKind::Priority {
        let response = match s.kind() {
            ChoiceKind::ChooseHybrid => Response::Pick(vec![1]),
            ChoiceKind::PayMana => Response::Pick(vec![0]),
            other => panic!("unexpected {other:?}"),
        };
        let a = engine_core::step(&mut loaded, response.clone()).unwrap();
        let b = engine_core::step(&mut cloned, response.clone()).unwrap();
        assert_eq!(a.truth, b.truth);
        s.respond(response);
        assert_eq!(s.st.state_hash(), loaded.state_hash());
        assert_eq!(s.st.log_hash, cloned.log_hash);
    }
    assert_eq!(payments(&s), [vec![W, R]]);
    choose(&mut other, &[U]);
    // There is only one Island, so the second choice is forced.
    other.pay();
    assert_eq!(payments(&other), [vec![U, R]]);
}

// CR 602.2b, 601.2g–h. A mana ability of the very artifact that needs to
// tap for this activation cannot pay for it. Its colors still count for identity.
#[test]
fn activated_hybrid_reserves_its_tap_and_sacrifice() {
    let artifact = "Name:Test Prism Seal\nManaCost:1\nTypes:Artifact\n\
        A:AB$ Mana | Cost$ T | Produced$ W | SpellDescription$ Text.\n\
        A:AB$ Draw | Cost$ WU WU T Sac<1/CARDNAME> | NumCards$ 2 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scenario(&[artifact], &["Island"]);
    let seal = sc.card(P, Zone::Battlefield, "Test Prism Seal");
    let s = Script::new(sc.build());
    assert!(!s.has(|_, o| matches!(o, OptionDesc::ActivateAbility{source,..} if *source==seal)));
    let mut sc = scenario(&[artifact], &["Island", "Island", "Plains"]);
    let seal = sc.card(P, Zone::Battlefield, "Test Prism Seal");
    let mut s = Script::new(sc.build());
    assert_eq!(
        color_identity(s.st.catalog.get(s.st.object(seal).card)),
        [Color::White, Color::Blue]
    );
    s.activate("Test Prism Seal");
    assert_eq!(splits(&s), [vec![W, U], vec![U, U]]);
    choose(&mut s, &[W, U]);
    s.pay();
    assert_eq!(payments(&s), [vec![W, U]]);
    assert!(s.find(P, Zone::Graveyard, "Test Prism Seal").is_some());
    s.pass_all();
    assert_eq!(s.st.zones.hands[P.index()].len(), 2);
}

// CR 118.9c, 702.34a. Announce the flashback cost, not the normal cost.
// The spell retains its printed mana cost and colors on the stack.
#[test]
fn only_the_selected_cost_is_announced() {
    let spell = "Name:Test Prism Memory\nManaCost:BG\nTypes:Sorcery\nK:Flashback:RW\n\
        A:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scenario(&[spell], &["Plains", "Mountain", "Forest"]);
    sc.card(P, Zone::Graveyard, "Test Prism Memory");
    let mut s = Script::new(sc.build());
    s.cast_with("Test Prism Memory");
    assert_eq!(splits(&s), [vec![W], vec![R]]);
    choose(&mut s, &[R]);
    s.pay();
    assert_eq!(payments(&s), [vec![R]]);
    let spell_id = s.st.stack.last().unwrap().id;
    assert_eq!(chars(&s.st, spell_id).colors, [Color::Black, Color::Green]);
    assert_eq!(
        color_identity(s.st.catalog.get(s.st.object(spell_id).card)),
        [Color::White, Color::Black, Color::Red, Color::Green]
    );
    s.pass_all();
    assert!(s.find(P, Zone::Exile, "Test Prism Memory").is_some());
}

// CR 118.12, 603.5. A cost on a trigger is paid only on accepting the "may".
#[test]
fn triggered_payment_happens_on_resolution_and_contributes_to_identity() {
    let gift = "Name:Test Prism Gift\nManaCost:0\nTypes:Artifact\n\
        T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ TrigDraw | TriggerDescription$ Text.\n\
        SVar:TrigDraw:AB$ Draw | Cost$ WU | Defined$ You | NumCards$ 1\nOracle:Text.";
    for accept in [true, false] {
        let mut sc = scenario(&[gift], &["Island", "Plains"]);
        let id = sc.card(P, Zone::Hand, "Test Prism Gift");
        let mut s = Script::new(sc.build());
        assert_eq!(
            color_identity(s.st.catalog.get(s.st.object(id).card)),
            [Color::White, Color::Blue]
        );
        s.cast("Test Prism Gift").pass_all().pass_all();
        assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
        if accept {
            s.pick("pay", |_, o| matches!(o, OptionDesc::Accept));
            choose(&mut s, &[U]);
            s.pay();
            assert_eq!(payments(&s), [vec![U]]);
        } else {
            s.pick("decline", |_, o| matches!(o, OptionDesc::Decline));
            assert!(payments(&s).is_empty());
        }
        assert_eq!(s.st.zones.hands[P.index()].len(), usize::from(accept));
    }
}

// CR 118.7a, 601.2f, 702.51a. A generic reduction can't erase a hybrid
// symbol. A creature with both colors can convoke either half, once.
#[test]
fn reduced_cost_still_needs_a_creature_per_symbol() {
    let gift = "Name:Test Prism Chorus\nManaCost:1 WU WU\nTypes:Sorcery\nK:Convoke\n\
        A:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Convoke\\nYou gain 2 life.";
    let discount = "Name:Test Prism Music\nManaCost:1\nTypes:Artifact\n\
        S:Mode$ ReduceCost | ValidCard$ Sorcery | Type$ Spell | Activator$ You | Amount$ 3 | Description$ Text.\nOracle:Text.";
    let elf = creature("WU");
    let mut sc = scenario(
        &[gift, discount, &elf],
        &["Test Prism Music", "Test Prism Elf"],
    );
    sc.card(P, Zone::Hand, "Test Prism Chorus");
    assert!(!Script::new(sc.build()).can_cast("Test Prism Chorus"));

    let mut sc = scenario(
        &[gift, discount, &elf],
        &["Test Prism Music", "Test Prism Elf", "Test Prism Elf"],
    );
    sc.card(P, Zone::Hand, "Test Prism Chorus");
    let mut s = Script::new(sc.build());
    s.cast("Test Prism Chorus");
    assert_eq!(splits(&s), [vec![W, W], vec![W, U], vec![U, U]]);
    choose(&mut s, &[W, U]);
    s.pick("convoke white", |_, o| {
        matches!(o, OptionDesc::TapToPay { mana: Some(W), .. })
    });
    assert!(
        s.options()
            .iter()
            .all(|o| matches!(o, OptionDesc::TapToPay { mana: Some(U), .. }))
    );
    s.pay().pass_all();
    assert_eq!(s.st.player(P).life, 42);
    assert!(payments(&s).iter().all(|m| m.is_empty()));
}

// D-1282. CR 107.4e, 202.3f, 601.2b and 601.2f.
#[test]
fn announce_each_distinct_monocolored_split_before_targets() {
    let spell = "Name:Test Blue Beam\nManaCost:2U 2/U 2U\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Player | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
    for generic in 0..=3 {
        let mut sc = scenario(&[spell], &["Island"; 6]);
        sc.card(P, Zone::Hand, "Test Blue Beam");
        let mut s = Script::new(sc.build());
        s.cast("Test Blue Beam");
        assert_eq!(s.kind(), ChoiceKind::ChooseHybrid);
        assert_eq!(s.options().len(), 4);
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.pick(
            "expanded mana cost",
            |_, o| matches!(o,OptionDesc::MonocoloredHybrid{cost} if cost.mana_value()==3+generic),
        );
        assert_eq!(s.count(|e|matches!(e,Event::MonocoloredHybridChosen{cost,..} if cost.mana_value()==3+generic)),1);
        s.target_player(Q).pay();
        let id = s.st.stack[0].id;
        let c = chars(&s.st, id);
        assert_eq!(c.colors, [Color::Blue]);
        assert_eq!(c.mana_value(), 6);
        assert_eq!(c.mana_cost.unwrap().to_text(), "{2/U}{2/U}{2/U}");
        assert_eq!(payments(&s), [vec![U; 3 + generic as usize]]);
        s.pass_all();
        assert_eq!(s.st.player(Q).life, 39);
    }
}

#[test]
fn check_exact_affordability_and_one_devotion_per_printed_symbol() {
    let elf = creature("2W 2U 2W");
    for (lands, ok, paid) in [
        (&["Plains", "Island", "Plains"][..], true, 3),
        (&["Forest"; 5][..], false, 0),
        (&["Forest"; 6][..], true, 6),
        (&["Island", "Island", "Island", "Island"][..], false, 0),
        (&["Island", "Forest", "Plains", "Forest"][..], true, 4),
    ] {
        let mut sc = scenario(&[&elf], lands);
        sc.card(P, Zone::Hand, "Test Prism Elf");
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast("Test Prism Elf"), ok, "{lands:?}");
        if !ok {
            continue;
        }
        s.cast("Test Prism Elf").pay().pass_all();
        let id = s.find(P, Zone::Battlefield, "Test Prism Elf").unwrap();
        assert_eq!(payments(&s)[0].len(), paid);
        assert_eq!(
            color_identity(s.st.card_def(id)),
            [Color::White, Color::Blue]
        );
        assert_eq!(
            count_amount(&s.st, &Amount::Devotion(vec![Color::White]), id, P),
            2
        );
        assert_eq!(
            count_amount(
                &s.st,
                &Amount::Devotion(vec![Color::White, Color::Blue]),
                id,
                P
            ),
            3
        );
    }
}

#[test]
fn generic_reductions_apply_after_announcing_monocolored_hybrid() {
    let cut = "Name:Test Elf Mentor\nManaCost:1\nTypes:Artifact\nS:Mode$ ReduceCost | ValidCard$ Creature | Activator$ You | Type$ Spell | Amount$ 2 | Description$ Text.\nOracle:Text.";
    let elf = creature("2W 2U");
    let mut sc = scenario(&[&elf, cut], &["Plains"]);
    sc.card(P, Zone::Battlefield, "Test Elf Mentor");
    sc.card(P, Zone::Hand, "Test Prism Elf");
    let mut s = Script::new(sc.build());
    s.cast("Test Prism Elf").pay().pass_all();
    assert_eq!(payments(&s), [vec![W]]);
    assert_eq!(
        s.count(
            |e| matches!(e,Event::MonocoloredHybridChosen{cost,..} if cost.to_text()=="{W}{2}")
        ),
        1
    );
}

#[test]
fn nongeneric_mana_can_pay_only_the_colored_side() {
    let rock = "Name:Test Fixed Stone\nManaCost:2\nTypes:Artifact\nA:AB$ Mana | Cost$ T | Produced$ W U | RestrictValid$ CantPayGenericCosts | SpellDescription$ Text.\nOracle:Text.";
    for (cost, ok) in [("2W 2U", true), ("2G", false), ("2W 2W", false)] {
        let elf = creature(cost);
        let mut sc = scenario(&[&elf, rock], &[]);
        sc.card(P, Zone::Battlefield, "Test Fixed Stone");
        sc.card(P, Zone::Hand, "Test Prism Elf");
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast("Test Prism Elf"), ok);
        if ok {
            s.cast("Test Prism Elf").pay().pass_all();
            assert!(s.find(P, Zone::Battlefield, "Test Prism Elf").is_some());
        }
    }
}

// D-1438. CR 107.4e, 202.3f, 601.2b and 700.5.
const PRISM_STONE: &str = "Name:Test Prism Quarry\nManaCost:no cost\nTypes:Land\n\
    A:AB$ Mana | Cost$ T | Produced$ C | SpellDescription$ Text.\nOracle:Text.";

#[test]
fn colorless_hybrid_requires_the_announced_type_and_counts_the_colored_half() {
    use ManaType::Colorless as C;
    let elf = creature("CU CU");
    let mut sc = scenario(&[&elf, PRISM_STONE], &["Forest", "Test Prism Quarry"]);
    sc.card(P, Zone::Hand, "Test Prism Elf");
    assert!(!Script::new(sc.build()).can_cast("Test Prism Elf"));
    for split in [[U, U], [U, C], [C, C]] {
        let mut sc = scenario(
            &[&elf, PRISM_STONE],
            &["Test Prism Quarry", "Test Prism Quarry", "Island", "Island"],
        );
        sc.card(P, Zone::Hand, "Test Prism Elf");
        let mut s = Script::new(sc.build());
        s.cast("Test Prism Elf");
        assert_eq!(splits(&s), [vec![U, U], vec![U, C], vec![C, C]]);
        s.st = load_json(&save_json(&s.st)).unwrap();
        choose(&mut s, &split);
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.pay();
        assert_eq!(payments(&s), [split.to_vec()]);
        let c = chars(&s.st, s.st.stack[0].id);
        assert_eq!(c.colors, [Color::Blue]);
        assert_eq!(c.mana_value(), 2);
        let cost = c.mana_cost.unwrap();
        assert_eq!(cost.to_text(), "{C/U}{C/U}");
        assert_eq!(cost.devotion(&[Color::Blue]), 2);
    }
}

#[test]
fn colorless_hybrid_works_in_activation_costs_and_keeps_identity_with_devoid() {
    let card = "Name:Test Prism Mechanic\nManaCost:CW CU CB CR\nTypes:Creature Elf\nPT:2/3\nK:Devoid\n\
        A:AB$ GainLife | Cost$ CG | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Devoid";
    let mut sc = scenario(&[card, PRISM_STONE], &["Test Prism Quarry", "Forest"]);
    let id = sc.card(P, Zone::Battlefield, "Test Prism Mechanic");
    let mut s = Script::new(sc.build());
    assert!(chars(&s.st, id).colors.is_empty());
    assert_eq!(chars(&s.st, id).mana_value(), 4);
    assert_eq!(color_identity(s.st.card_def(id)), Color::ALL);
    s.activate("Test Prism Mechanic");
    assert_eq!(splits(&s), [vec![G], vec![ManaType::Colorless]]);
    choose(&mut s, &[ManaType::Colorless]);
    s.pay().pass_all();
    assert_eq!(payments(&s), [vec![ManaType::Colorless]]);
    assert_eq!(s.st.player(P).life, 43);
}

#[test]
fn old_and_extended_payment_requirements_round_trip() {
    for (cost, slots) in [("{W/U}", 10), ("{C/R}{B/R}{C/B}", 15)] {
        let req = ManaRequirement::from_cost(&ManaCost::parse(cost).unwrap(), 0);
        let wire = serde_json::to_value(req).unwrap();
        assert_eq!(wire["hybrid"].as_array().unwrap().len(), slots);
        assert_eq!(
            serde_json::from_value::<ManaRequirement>(wire).unwrap(),
            req
        );
    }
    for bad in ["{C/C}", "{C/P}", "{C/2}", "{C/W/B}"] {
        assert!(ManaCost::parse(bad).is_err());
    }
}

const NAME: &str = "Test Prism Envoy";
const ENVOY: &str = "Name:Test Prism Envoy\nManaCost:2 WU WU\nTypes:Creature Elemental\nPT:3/3\nK:Evoke:WU WU\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | CheckSVar$ CastSA>Count$Adamant_2.White.2.0 | ValidCard$ Card.Self | Execute$ White | TriggerDescription$ Text.\n\
SVar:White:DB$ GainLife | LifeAmount$ 3\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | CheckSVar$ CastSA>Count$Adamant_2.Blue.2.0 | ValidCard$ Card.Self | Execute$ Blue | TriggerDescription$ Text.\n\
SVar:Blue:DB$ Draw\n\
Oracle:When this creature enters, if {W}{W} was spent to cast it, you gain 3 life.\\nWhen this creature enters, if {U}{U} was spent to cast it, draw a card.\\nEvoke {W/U}{W/U}";

#[test]
fn cost_paid_with_four_mana_meets_both_entry_conditions_even_with_a_single_hybrid_color() {
    let mut sc = scenario(&[ENVOY], &["Plains", "Plains", "Island", "Island"]);
    let card = sc.card(P, Zone::Hand, NAME);
    let mut s = Script::new(sc.build());
    let text = card_model::describe::rules_text(s.st.card_def(card)).join(" ");
    for pair in ["{W}{W}", "{U}{U}"] {
        assert!(
            text.contains(&format!("if {pair} was spent to cast it")),
            "{text}"
        );
    }
    s.cast(NAME);
    choose(&mut s, &[W, W]);
    s.pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    assert_eq!(s.options().len(), 2);
    s.respond(Response::Order(vec![1, 0])).pass_all().pass_all();
    assert_eq!(s.st.player(P).life, 43);
    assert_eq!(s.st.player(P).drawn_this_turn, 1);
    assert!(s.find(P, Zone::Battlefield, NAME).is_some());
}

#[test]
fn evoke_checks_units_of_actual_mana_even_when_sacrificed_before_the_trigger_resolves() {
    for (left, right, life, cards) in [
        ("Plains", "Plains", 43, 0),
        ("Island", "Island", 40, 1),
        ("Plains", "Island", 40, 0),
    ] {
        let mut sc = scenario(&[ENVOY], &[left, right]);
        sc.card(P, Zone::Hand, NAME);
        let mut s = Script::new(sc.build());
        s.cast_with(NAME).pay().pass_all();
        let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
        for (g, order) in [(&mut s, vec![0, 1]), (&mut copy, vec![1, 0])] {
            if left == right {
                assert_eq!(g.kind(), ChoiceKind::OrderTriggers);
                g.respond(Response::Order(order)).pass_all();
            }
            assert_eq!(g.st.stack.len(), 1);
            g.pass_all();
            assert!(g.find(P, Zone::Graveyard, NAME).is_some());
            assert_eq!(g.st.player(P).life, life);
            assert_eq!(g.st.player(P).drawn_this_turn, cards);
        }
    }
}

#[test]
fn a_returned_object_is_not_cast_again() {
    let summon = "Name:Test Prism Rise\nManaCost:0\nTypes:Sorcery\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Creature.YouOwn | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scenario(&[ENVOY, summon], &["Plains", "Plains"]);
    sc.cards(P, Zone::Hand, &[NAME, "Test Prism Rise"]);
    let mut s = Script::new(sc.build());
    s.cast_with(NAME)
        .pay()
        .pass_all()
        .respond(Response::Order(vec![0, 1]))
        .pass_all()
        .pass_all();
    let id = s.find(P, Zone::Graveyard, NAME).unwrap();
    s.cast("Test Prism Rise").target_object(id).pay().pass_all();
    assert!(s.st.stack.is_empty());
    assert!(s.find(P, Zone::Battlefield, NAME).is_some());
    assert_eq!(s.st.player(P).life, 43);
}

#[test]
fn other_adamant_branches_and_comparisons_are_rejected() {
    for bad in [
        ENVOY.replace("White.2.0", "White.2.1"),
        ENVOY.replace("White.2.0", "White.2.0 | SVarCompare$ EQ0"),
        ENVOY.replace("White.2.0", "All.2.0"),
        ENVOY.replace("Card.Self", "Creature.YouCtrl"),
        ENVOY.replace("CastSA>", ""),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
