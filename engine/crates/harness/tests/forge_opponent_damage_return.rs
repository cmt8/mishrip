//! D-2466. CR 118.12, 120.2b, 400.7e, 603.10a, 608.2b and 615.6.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, events::DamageTarget,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const RELAY: &str = "Name:Test Glass Relay\nManaCost:0\nTypes:Enchantment\n\
T:Mode$ ChangesZone | ValidCard$ Artifact.YouOwn+!token | Origin$ Battlefield | Destination$ Graveyard | TriggerZones$ Battlefield | Execute$ Salvage | TriggerDescription$ Text.\n\
SVar:Salvage:DB$ ChangeZone | Defined$ TriggeredNewCardLKICopy | Origin$ Graveyard | Destination$ Hand | ValidTgts$ Opponent | UnlessPayer$ Targeted | UnlessCost$ DamageYou<4> | IsCurse$ True | Hidden$ True | DefinedPlayer$ You\nOracle:Return it unless target opponent takes damage.";
const COIN: &str = "Name:Test Glass Coin\nManaCost:0\nTypes:Artifact\nOracle:Text.";
const KILL: &str = "Name:Test Crack Glass\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact\nOracle:Text.";
const ALL: &str = "Name:Test Glass Flood\nManaCost:0\nTypes:Instant\nA:SP$ DestroyAll | ValidCards$ Permanent\nOracle:Text.";
const SHIELD: &str = "Name:Test Glass Shield\nManaCost:0\nTypes:Instant\nA:SP$ PreventDamage | ValidTgts$ Any | Amount$ 4\nOracle:Text.";
const SAFE: &str = "Name:Test Glass Mist\nManaCost:0\nTypes:Enchantment\nK:Flash\nS:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";
const EXILE: &str = "Name:Test Glass Vault\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[RELAY, COIN, KILL, ALL, SHIELD, SAFE, EXILE], &[]),
        2466,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Battlefield, "Test Glass Relay");
    sc.cards(
        A,
        Hand,
        &[
            "Test Crack Glass",
            "Test Glass Flood",
            "Test Glass Shield",
            "Test Glass Vault",
        ],
    );
    sc.card(B, Hand, "Test Glass Mist");
    sc
}

fn answer(s: &mut Script, player: PlayerId, damage: bool) {
    assert!(matches!(s.kind(), ChoiceKind::ChooseOne { .. }));
    assert_eq!(s.who(), player);
    assert_eq!(s.options().len(), 2);
    assert!(matches!(&s.options()[0],OptionDesc::Instruction{text,..} if text.contains("damage")));
    s.respond(Response::Pick(vec![usize::from(!damage)]));
}

#[test]
fn owner_gets_the_choice_of_target_even_for_an_opponents_permanent() {
    for accept in [false, true] {
        let mut sc = scene();
        let coin = sc.card(A, Battlefield, "Test Glass Coin");
        sc.st.objects.get_mut(&coin).unwrap().controller = B;
        let mut s = Script::new(sc.build());
        let relay = s.find(A, Battlefield, "Test Glass Relay").unwrap();
        let text = rules_text(s.st.card_def(relay)).join(" ").to_lowercase();
        assert!(
            text.contains("target opponent")
                && text.contains("4 damage")
                && text.contains("return"),
            "{text}"
        );
        s.cast("Test Crack Glass").target_object(coin).pass_all();
        assert_eq!(s.who(), A);
        assert_eq!(s.options().len(), 2);
        s.target_player(C).pass_all();
        let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut restored] {
            answer(g, C, accept);
            assert_eq!(g.st.player(C).life, if accept { 36 } else { 40 });
            assert!(
                g.find(A, if accept { Graveyard } else { Hand }, "Test Glass Coin")
                    .is_some()
            );
            assert_eq!(g.count(|e|matches!(e,Event::DamageDealt{source,target:DamageTarget::Player(C),amount:4,combat:false} if *source==relay)),usize::from(accept));
        }
        assert_eq!(s.st.state_hash(), restored.st.state_hash());
    }
}

#[test]
fn preventing_the_damage_does_not_reopen_the_return() {
    let mut sc = scene();
    let id = sc.card(A, Battlefield, "Test Glass Coin");
    let mut s = Script::new(sc.build());
    s.cast("Test Glass Shield").target_player(B).pass_all();
    s.cast("Test Crack Glass")
        .target_object(id)
        .pass_all()
        .target_player(B)
        .pass_all();
    answer(&mut s, B, true);
    assert_eq!(s.st.player(B).life, 40);
    assert!(s.find(A, Graveyard, "Test Glass Coin").is_some());
}

#[test]
fn an_exiled_card_cannot_return_but_the_choice_remains() {
    for accept in [false, true] {
        let mut sc = scene();
        let id = sc.card(A, Battlefield, "Test Glass Coin");
        let mut s = Script::new(sc.build());
        s.cast("Test Crack Glass")
            .target_object(id)
            .pass_all()
            .target_player(B);
        let card = s.find(A, Graveyard, "Test Glass Coin").unwrap();
        s.cast("Test Glass Vault")
            .target_object(card)
            .pass_all()
            .pass_all();
        answer(&mut s, B, accept);
        assert_eq!(s.st.player(B).life, if accept { 36 } else { 40 });
        assert!(s.find(A, Exile, "Test Glass Coin").is_some());
    }
}

#[test]
fn simultaneous_departures_retain_the_source_for_damage() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Glass Coin");
    let mut s = Script::new(sc.build());
    let relay = s.find(A, Battlefield, "Test Glass Relay").unwrap();
    s.cast("Test Glass Flood")
        .pass_all()
        .keep_graveyard_order()
        .target_player(B)
        .pass_all();
    answer(&mut s, B, true);
    assert_eq!(s.count(|e|matches!(e,Event::DamageDealt{source,target:DamageTarget::Player(B),amount:4,combat:false} if *source==relay)),1);
}

#[test]
fn illegal_opponent_stops_the_trigger_and_tokens_and_borrowed_cards_never_trigger() {
    for mode in 0..3 {
        let mut sc = scene();
        let id = sc.card(
            if mode == 1 { B } else { A },
            Battlefield,
            "Test Glass Coin",
        );
        let o = sc.st.objects.get_mut(&id).unwrap();
        o.controller = A;
        o.is_token = mode == 2;
        let mut s = Script::new(sc.build());
        s.cast("Test Crack Glass").target_object(id).pass_all();
        if mode == 0 {
            s.target_player(B)
                .pass()
                .cast("Test Glass Mist")
                .pass_all()
                .pass_all();
            assert!(s.find(A, Graveyard, "Test Glass Coin").is_some());
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.st.stack.is_empty());
        assert_eq!(s.st.player(B).life, 40);
    }
}

#[test]
fn unrelated_payers_and_changed_payment_shapes_stay_blocked() {
    for bad in [
        RELAY.replace("Targeted", "You"),
        RELAY.replace("DamageYou<4>", "DamageYou<X>"),
        RELAY.replace("DamageYou<4>", "PayLife<4>"),
        RELAY.replace("YouOwn", "YouCtrl"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
