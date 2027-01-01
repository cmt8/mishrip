//! D-2708. A graveyard grant can permit land plays as well as spells.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, layers::chars,
    players::may_play_from, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const MAGE: &str = "Test Quill Mage";
const LAND: &str = "Test White Sand";
const CAT: &str = "Test Sand Cat";
const COIN: &str = "Test Sand Coin";
const MAGE_SCRIPT: &str = "Name:Test Quill Mage\nManaCost:2\nTypes:Legendary Creature Wizard\nPT:2/3\n\
S:Mode$ ReduceCost | ValidCard$ Legendary | Type$ Spell | Activator$ You | Amount$ 1 | Description$ Text.\n\
A:AB$ Animate | Cost$ ExileFromGrave<2/Card.Legendary/legendary card> | staticAbilities$ Play | Defined$ ValidGraveyard Card.Legendary+YouOwn | SpellDescription$ Text.\n\
SVar:Play:Mode$ Continuous | Affected$ Card.Self | AffectedZone$ Graveyard | EffectZone$ Graveyard | MayPlay$ True | Description$ Text.\nOracle:Text.";
const LAND_SCRIPT: &str = "Name:Test White Sand\nManaCost:no cost\nTypes:Legendary Land\nOracle:";
const CAT_SCRIPT: &str =
    "Name:Test Sand Cat\nManaCost:1 W\nTypes:Legendary Creature Cat\nPT:1/1\nOracle:";
const COIN_SCRIPT: &str = "Name:Test Sand Coin\nManaCost:0\nTypes:Legendary Artifact\nOracle:";
const FROG: &str = "Name:Test Sand Frog\nManaCost:0\nTypes:Creature Frog\nPT:1/2\nOracle:";
const KILL: &str = "Name:Test Sand Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn scene() -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                MAGE_SCRIPT,
                LAND_SCRIPT,
                CAT_SCRIPT,
                COIN_SCRIPT,
                FROG,
                KILL,
            ],
            &[],
        ),
        2708,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 7);
    }
    let mage = sc.card(A, Battlefield, MAGE);
    sc.card(A, Graveyard, "Test Sand Frog");
    sc.card(B, Graveyard, COIN);
    (sc, mage)
}

fn activate(s: &mut Script, cards: &[ObjectId]) {
    s.activate(MAGE);
    assert_eq!(s.kind(), ChoiceKind::ExileFromGraveyard);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 2, max: 2 });
    assert_eq!(s.options().len(), cards.len());
    let choices: Vec<_> = cards
        .iter()
        .map(|&card| {
            s.options()
                .iter()
                .position(|o| *o == OptionDesc::Card { card })
                .unwrap()
        })
        .collect();
    s.respond(Response::Pick(choices[..2].to_vec())).pay();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.zones.exile.len(), 2);
    for &id in &cards[..2] {
        assert!(!s.st.still_there(id));
    }
    for &id in &cards[2..] {
        assert!(!may_play_from(&s.st, A, id));
    }
}

#[test]
fn two_exiled_cards_must_be_legendary_and_in_your_graveyard() {
    let (mut sc, mage) = scene();
    sc.card(A, Graveyard, COIN);
    sc.card(A, Hand, LAND);
    let s = Script::new(sc.build());
    assert!(
        !s.options()
            .iter()
            .any(|o| matches!(o,OptionDesc::ActivateAbility {source,..} if *source==mage))
    );
    let text = rules_text(s.st.card_def(mage)).join(" ");
    assert!(
        text.contains("Exile two legendary cards") && text.contains("may play this card"),
        "{text}"
    );
}

#[test]
fn land_plays_still_use_the_turn_limit_and_spells_need_normal_timing_and_colored_payment() {
    let (mut sc, _) = scene();
    let cards = [COIN, COIN, LAND, LAND, CAT].map(|name| sc.card(A, Graveyard, name));
    let [_, _, land, other, cat] = cards;
    sc.card(A, Battlefield, "Plains");
    sc.card(A, Hand, "Forest");
    let mut s = Script::new(sc.build());
    activate(&mut s, &cards);
    s.pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        assert!(g.can_cast(CAT));
        assert!(!g.can_cast("Test Sand Frog"));
        assert!(may_play_from(&g.st, A, cat));
        g.cast(CAT).pay();
        assert_eq!(chars(&g.st, g.st.stack.last().unwrap().id).mana_value(), 2);
        assert!(may_play_from(&g.st, A, land));
        assert!(!g.options().contains(&OptionDesc::PlayLand { card: land }));
        g.pass_all();
        assert!(g.options().contains(&OptionDesc::PlayLand { card: other }));
        g.pick("play from graveyard", |_, o| {
            *o == OptionDesc::PlayLand { card: land }
        });
        assert!(g.find(A, Battlefield, LAND).is_some());
        assert!(may_play_from(&g.st, A, other));
        assert!(
            !g.options()
                .iter()
                .any(|o| matches!(o, OptionDesc::PlayLand { .. }))
        );
        g.pass_all().pass_all();
        assert_eq!(g.st.turn.active, B);
        assert!(!may_play_from(&g.st, A, other));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn a_departed_source_can_get_its_own_permission_but_no_longer_discounts_the_spell() {
    for before in [false, true] {
        let (mut sc, mage) = scene();
        let cards = [COIN, COIN, CAT].map(|name| sc.card(A, Graveyard, name));
        sc.card(A, Battlefield, "Plains");
        sc.card(A, Hand, "Test Sand Fall");
        let mut s = Script::new(sc.build());
        activate(&mut s, &cards);
        if !before {
            s.pass_all();
            assert!(s.can_cast(CAT));
        }
        s.cast("Test Sand Fall").target_object(mage).pass_all();
        if before {
            s.pass_all();
        }
        let fallen = s.find(A, Graveyard, MAGE).unwrap();
        assert_eq!(may_play_from(&s.st, A, fallen), before);
        assert!(may_play_from(&s.st, A, cards[2]));
        assert!(!s.can_cast(CAT));
        assert!(!s.can_cast(MAGE));
    }
}

#[test]
fn a_card_returning_to_the_graveyard_needs_a_new_grant() {
    let (mut sc, _) = scene();
    let cards = [COIN, COIN, CAT].map(|name| sc.card(A, Graveyard, name));
    sc.cards(A, Battlefield, &["Plains"; 2]);
    sc.card(A, Hand, "Test Sand Fall");
    let mut s = Script::new(sc.build());
    activate(&mut s, &cards);
    s.pass_all()
        .cast(CAT)
        .pay()
        .pass_all()
        .cast("Test Sand Fall")
        .target(CAT)
        .pass_all();
    let returned = s.find(A, Graveyard, CAT).unwrap();
    assert_ne!(returned, cards[2]);
    assert!(!may_play_from(&s.st, A, returned));
    assert!(!s.can_cast(CAT));
}

#[test]
fn malformed_grants_and_broader_payment_conditions_fail_closed() {
    for bad in [
        MAGE_SCRIPT.replace("Card.Legendary+YouOwn", "Card.Legendary+OppOwn"),
        MAGE_SCRIPT.replace("Card.Legendary+YouOwn", "Card.Legendary+Flying+YouOwn"),
        MAGE_SCRIPT.replace("Card.Self |", "Card.Self+nonLand |"),
        MAGE_SCRIPT.replace(
            "MayPlay$ True",
            "MayPlay$ True | MayPlayWithoutManaCost$ True",
        ),
        MAGE_SCRIPT.replace("EffectZone$ Graveyard", "EffectZone$ Exile"),
        MAGE_SCRIPT.replace("2/Card.Legendary/", "2/Card.Legendary+Flying/"),
        MAGE_SCRIPT.replace("ExileFromGrave", "ExileFromHand"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn the_legendary_discount_cannot_pay_colored_mana_or_bypass_normal_timing() {
    for land in ["Forest", "Plains"] {
        let (mut sc, _) = scene();
        let cards = [COIN, COIN, CAT].map(|name| sc.card(A, Graveyard, name));
        sc.card(A, Battlefield, land);
        sc.card(A, Hand, "Test Sand Fall");
        let opposing = sc.card(B, Graveyard, CAT);
        let frog = sc.card(A, Battlefield, "Test Sand Frog");
        let mut s = Script::new(sc.build());
        activate(&mut s, &cards);
        s.pass_all();
        assert!(may_play_from(&s.st, A, cards[2]));
        assert!(!may_play_from(&s.st, B, opposing));
        assert_eq!(s.can_cast(CAT), land == "Plains");
        s.cast("Test Sand Fall").target_object(frog);
        assert!(!s.can_cast(CAT));
    }
}
