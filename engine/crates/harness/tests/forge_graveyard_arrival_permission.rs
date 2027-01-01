//! D-2032. See docs/rules-notes/d2032-graveyard-arrival.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SEEK: &str = "Name:Test Gravel Seeker\nManaCost:0\nTypes:Creature Mole\nPT:2/2\n\
 S:Mode$ Continuous | EffectZone$ Battlefield | AffectedZone$ Graveyard | Affected$ Creature.YouOwn+nonLand+ThisTurnEntered+!ThisTurnEnteredFrom_Battlefield | Condition$ PlayerTurn | MayPlayLimit$ 1 | MayPlay$ True | Description$ Text.\n\
 T:Mode$ AttackersDeclared | AttackingPlayer$ You | Execute$ Find | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
 SVar:Find:AB$ Draw | Cost$ 1 Discard<1/Card>\nOracle:Text.";
const PET: &str =
    "Name:Test Gravel Moth\nManaCost:0\nTypes:Creature Insect\nPT:2/2\nK:Flash\nOracle:Text.";
const EGG: &str = "Name:Test Gravel Egg\nManaCost:G\nTypes:Creature Egg\nPT:0/1\nOracle:Text.";
const MILL: &str = "Name:Test Gravel Tide\nManaCost:0\nTypes:Instant\nA:SP$ Mill | Defined$ Player | NumCards$ 2 | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Gravel Spike\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn scene(p: PlayerId, step: Step) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SEEK, PET, EGG, MILL, KILL], &[]),
        2032,
    );
    sc.turn(p, step);
    for player in [A, B] {
        sc.library(player, "Forest", 8);
        sc.cards(player, Library, &["Test Gravel Moth", "Test Gravel Egg"]);
        sc.card(player, Graveyard, "Test Gravel Moth");
    }
    sc
}

fn choices(s: &Script) -> Vec<ObjectId> {
    s.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::ZoneCast { card, .. } => Some(*card),
            _ => None,
        })
        .collect()
}

fn mill(s: &mut Script) {
    s.cast("Test Gravel Tide").pass_all();
    while s.kind() == ChoiceKind::OrderGraveyard {
        s.respond(Response::Order((0..s.options().len()).collect()));
    }
}

#[test]
fn cr400_7_only_current_graveyard_objects_and_one_cast_per_source() {
    for p in [A, B] {
        let mut sc = scene(p, Step::PrecombatMain);
        let id = sc.card(p, Battlefield, "Test Gravel Seeker");
        sc.card(p, Battlefield, "Forest");
        sc.cards(
            p,
            Hand,
            &[
                "Test Gravel Tide",
                "Test Gravel Spike",
                "Test Gravel Seeker",
            ],
        );
        let mut s = Script::new(sc.build());
        assert!(
            rules_text(s.st.card_def(id))
                .join(" ")
                .contains("except the battlefield")
        );
        assert!(choices(&s).is_empty());
        mill(&mut s);
        let cards = choices(&s);
        assert_eq!(cards.len(), 2);
        assert!(
            cards
                .iter()
                .all(|&card| s.st.object(card).owner == p && s.st.object(card).arrived.milled)
        );
        s.pick(
            "cast moth",
            |s, o| matches!(o,OptionDesc::ZoneCast{card,..} if s.name(*card)=="Test Gravel Moth"),
        )
        .pass_all();
        assert!(choices(&s).is_empty());
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.cast("Test Gravel Spike")
                .target("Test Gravel Moth")
                .pass_all();
            g.cast("Test Gravel Seeker").pass_all();
            let left = choices(g);
            assert_eq!(left.len(), 1);
            assert_eq!(g.name(left[0]), "Test Gravel Egg");
            g.pick("cast egg", |_, o| matches!(o, OptionDesc::ZoneCast { .. }));
            assert_eq!(g.kind(), ChoiceKind::PayMana);
            g.pay().pass_all();
            assert!(g.find(p, Battlefield, "Test Gravel Egg").is_some());
            assert!(choices(g).is_empty());
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn cr601_3_an_opponent_turn_blocks_even_flash_and_entries_expire_next_turn() {
    let mut sc = scene(B, Step::PostcombatMain);
    sc.card(A, Battlefield, "Test Gravel Seeker");
    sc.card(B, Hand, "Test Gravel Tide");
    let mut s = Script::new(sc.build());
    mill(&mut s);
    s.pass();
    assert_eq!(s.who(), A);
    assert!(choices(&s).is_empty());
    for _ in 0..20 {
        if s.st.turn.active == A {
            break;
        }
        s.pass_all();
    }
    assert_eq!(s.st.turn.active, A);
    assert!(choices(&s).is_empty());
}

#[test]
fn an_attack_payment_can_supply_a_new_graveyard_card() {
    let mut sc = scene(A, Step::BeginningOfCombat);
    sc.cards(A, Battlefield, &["Test Gravel Seeker", "Forest"]);
    sc.card(A, Hand, "Test Gravel Moth");
    let mut s = Script::new(sc.build());
    s.pass_all()
        .pick("attack", |_, o| {
            matches!(o, OptionDesc::Attack { defender: B, .. })
        })
        .pass_all();
    s.pick("pay", |_, o| {
        matches!(o, OptionDesc::Accept | OptionDesc::PayCost { .. })
    })
    .pay();
    if s.kind() != ChoiceKind::Priority {
        s.respond(Response::Pick(vec![0])).pay();
    }
    let offered = choices(&s);
    assert_eq!(offered.len(), 1);
    assert!(s.st.object(offered[0]).arrived.discarded);
    s.pick("cast discarded creature", |_, o| {
        matches!(o, OptionDesc::ZoneCast { .. })
    })
    .pass_all();
    assert!(s.find(A, Battlefield, "Test Gravel Moth").is_some());
}

#[test]
fn no_implicit_ownership_on_unreviewed_scripts() {
    for bad in [
        SEEK.replace("YouOwn+", ""),
        SEEK.replace("YouOwn+", "OppOwn+"),
        SEEK.replace("MayPlayLimit$ 1", "MayPlayLimit$ 2"),
        SEEK.replace("Condition$ PlayerTurn", "Condition$ NotPlayerTurn"),
        SEEK.replace(
            "!ThisTurnEnteredFrom_Battlefield",
            "!ThisTurnEnteredFrom_Hand",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
