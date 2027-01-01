//! D-1806. See docs/rules-notes/d1806-equip-alternatives.md.
use card_model::{CounterKind as C, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, player_view, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const TOOL: &str = "Test Bell";
const PET: &str = "Name:Test Little Owl\nManaCost:1\nTypes:Creature Bird\nPT:1/1\nOracle:";
const PRICE: &str = "RemoveAnyCounter<1/Any/CARDNAME/this equipment>";
const STATION: &str = "Name:Test Bell Tower\nManaCost:1\nTypes:Enchantment\n\
S:Mode$ AlternativeCost | ValidSA$ Activated.Equip | ValidPlayer$ You | Cost$ 0 | CheckSVar$ Count | SVarCompare$ LT1 | Condition$ PlayerTurn | Description$ Text.\n\
SVar:Count:Count$ThisTurnActivated_Activated.Equip+YouCtrl\nOracle:Text.";

fn bell(price: &str) -> String {
    format!(
        "Name:{TOOL}\nManaCost:1\nTypes:Artifact Equipment\nK:Equip:3:::AlternateCost$ {price}\nOracle:Text."
    )
}

fn scene(price: &str) -> (Scenario, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[&bell(price), PET, STATION], &[]),
        1806,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    let tool = sc.card(A, Battlefield, TOOL);
    let pet = sc.card(A, Battlefield, "Test Little Owl");
    sc.card(B, Battlefield, "Test Little Owl");
    (sc, tool, pet)
}

fn other(_: &Script, o: &OptionDesc) -> bool {
    matches!(o, OptionDesc::EquipAlternative { .. })
}

#[test]
fn two_printed_prices_and_a_free_offer_share_one_activation() {
    let (mut sc, tool, pet) = scene(PRICE);
    sc.cards(
        A,
        Battlefield,
        &["Forest", "Forest", "Forest", "Test Bell Tower"],
    );
    sc.counters(tool, C::CHARGE, 1);
    sc.counters(tool, C::SHIELD, 1);
    sc.counters(pet, C::CHARGE, 3);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(tool)).join(" ");
    assert!(
        text.contains("Pay {3} or remove") && text.contains("counter"),
        "{text}"
    );
    let routes: Vec<_> = s
        .options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::EquipForZero { ability, .. }
            | OptionDesc::EquipAlternative { ability, .. }
            | OptionDesc::ActivateAbility { ability, .. } => Some(*ability),
            _ => None,
        })
        .collect();
    assert_eq!(routes.len(), 3);
    assert!(routes.iter().all(|a| *a == routes[0]));
    s.pick("other price", other);
    assert_eq!(s.options().len(), 1);
    s.target_object(pet);
    assert_eq!(s.kind(), ChoiceKind::RemoveCounters);
    assert!(player_view(&s.st, B).decision.is_none());
    assert_eq!(s.options().len(), 2);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        let payment = g
            .options()
            .iter()
            .map(|o| match o {
                OptionDesc::CounterShare {
                    from: Target::Object(id),
                    kind: Some(k),
                } if *id == tool => u32::from(*k == C::CHARGE),
                _ => panic!("unexpected option {o:?}"),
            })
            .collect();
        g.respond(Response::Allocate(payment));
        assert_eq!(g.st.object(tool).counters_of(C::CHARGE), 0);
        assert_eq!(g.st.object(tool).counters_of(C::SHIELD), 1);
        assert_eq!(g.st.object(pet).counters_of(C::CHARGE), 3);
        assert_eq!(g.st.object(tool).attached_to, None);
        g.pass_all();
        assert_eq!(g.st.object(tool).attached_to, Some(pet));
        assert!(!g.has(|_, o| matches!(o, OptionDesc::EquipForZero { .. })));
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}

#[test]
fn payment_takes_only_the_selected_resource() {
    for pay_counter in [true, false] {
        let (mut sc, tool, pet) = scene(PRICE);
        let lands = [
            sc.card(A, Battlefield, "Forest"),
            sc.card(A, Battlefield, "Forest"),
            sc.card(A, Battlefield, "Forest"),
        ];
        sc.counters(tool, C::CHARGE, 1);
        let mut s = Script::new(sc.build());
        if pay_counter {
            s.pick("remove", other).target_object(pet);
        } else {
            s.activate(TOOL).target_object(pet).pay();
        }
        s.pass_all();
        assert_eq!(s.st.object(tool).attached_to, Some(pet));
        assert_eq!(
            s.st.object(tool).counters_of(C::CHARGE),
            u32::from(!pay_counter)
        );
        assert!(
            lands
                .iter()
                .all(|id| s.st.object(*id).tapped != pay_counter)
        );
        assert_ne!(s.has(other), pay_counter);
    }
}

#[test]
fn the_discard_route_requires_a_card_and_places_it_in_the_graveyard() {
    for discard in [false, true] {
        let (mut sc, tool, pet) = scene("Discard<1/Card>");
        if discard {
            sc.card(A, Hand, "Forest");
        }
        let mut s = Script::new(sc.build());
        assert_eq!(s.has(other), discard);
        assert!(!s.has(|_, o| matches!(o, OptionDesc::ActivateAbility { .. })));
        if discard {
            s.pick("discard", other)
                .target_object(pet)
                .respond(Response::Pick(vec![0]))
                .pass_all();
            assert!(s.find(A, Graveyard, "Forest").is_some());
            assert_eq!(s.st.object(tool).attached_to, Some(pet));
        }
    }
}

#[test]
fn a_colored_price_can_be_affordable_on_its_own_but_still_requires_sorcery_timing() {
    for (land, step, legal) in [
        ("Forest", Step::PrecombatMain, false),
        ("Swamp", Step::Upkeep, false),
        ("Swamp", Step::PrecombatMain, true),
    ] {
        let (mut sc, tool, pet) = scene("B");
        sc.turn(A, step);
        let id = sc.card(A, Battlefield, land);
        let mut s = Script::new(sc.build());
        assert!(!s.has(|_, o| matches!(o, OptionDesc::ActivateAbility { .. })));
        assert_eq!(s.has(other), legal);
        if legal {
            s.pick("pay black", other)
                .target_object(pet)
                .pay()
                .pass_all();
            assert_eq!(s.st.object(tool).attached_to, Some(pet));
            assert!(s.st.object(id).tapped);
        }
    }
}

#[test]
fn reject_unknown_or_mixed_costs_and_unsupported_selectors() {
    for bad in [
        "",
        "X",
        "3",
        "B T",
        "Discard<1/Creature>",
        "Discard<2/Card>",
        "RemoveAnyCounter<1/Any/Creature>",
        "B | ReduceCost$ X",
        "B:Another",
    ] {
        assert!(!forge_test_blockers(&bell(bad)).is_empty(), "{bad}");
    }
}
