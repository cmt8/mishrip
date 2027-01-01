//! D-1560. See docs/rules-notes/d1560-equipped-dealer.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Iron Hound";
const WATCH: &str = "Name:Test Iron Hound\nManaCost:2\nTypes:Artifact Creature Equipment Dog\nPT:2/2\nK:Reconfigure:1\n\
    T:Mode$ DamageDone | ValidSource$ Card.Self,Creature.EquippedBy | ValidTarget$ Player | CombatDamage$ True | Execute$ Shout | TriggerDescription$ Text.\n\
    SVar:Shout:DB$ Goad | Defined$ Valid Creature.ControlledBy Player.TriggeredTarget\nOracle:Reconfigure {1}";
const RIDER: &str =
    "Name:Test Plains Rider\nManaCost:1\nTypes:Creature Scout\nPT:1/2\nK:Shroud\nOracle:Text.";
const FALL: &str = "Name:Test Iron Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact\nOracle:Text.";
const SCOUT: &str =
    "Name:Test Plains Runner\nManaCost:0\nTypes:Creature Scout\nPT:1/2\nK:Flash\nOracle:Text.";

#[test]
fn only_the_actual_host_or_the_equipment_triggers_and_the_recipient_is_fixed() {
    for host in [false, true] {
        let mut sc = Scenario::new(
            GameConfig::commander(3),
            forge_test_catalog(&[WATCH, RIDER, FALL, SCOUT], &[]),
            1560,
        );
        for player in [A, B, C] {
            sc.library(player, "Forest", 6);
        }
        sc.turn(A, Step::PrecombatMain);
        let source = sc.card(A, Battlefield, NAME);
        let dealer = if host {
            sc.card(A, Battlefield, "Forest");
            sc.card(A, Battlefield, "Test Plains Runner")
        } else {
            source
        };
        let plain = sc.card(A, Battlefield, "Test Plains Rider");
        let mark = sc.card(B, Battlefield, "Test Plains Rider");
        let third = sc.card(C, Battlefield, "Test Plains Rider");
        sc.card(A, Hand, "Test Iron Fall");
        sc.card(B, Hand, "Test Plains Runner");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(source)).join(" ");
        assert!(
            text.contains("or the equipped creature") && text.contains("goad each creature"),
            "{text}"
        );
        if host {
            s.activate(NAME).target_object(dealer).pay().pass_all();
        }
        s.pass_all().pass_all();
        for (attacker, defender) in [(dealer, B), (plain, C)] {
            s.pick("attack", |_, o| {
                *o == OptionDesc::Attack { attacker, defender }
            });
        }
        s.pass_all();
        while s.kind() == ChoiceKind::DeclareBlockers {
            s.respond(Response::Pick(vec![]));
        }
        s.pass_all();
        assert_eq!(s.st.stack.len(), 1);
        s.cast("Test Iron Fall")
            .target_object(source)
            .pay()
            .pass_all();
        s.pass().cast("Test Plains Runner").pay().pass_all();
        let late = s.find(B, Battlefield, "Test Plains Runner").unwrap();
        let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut restored] {
            g.pass_all();
            for id in [mark, late] {
                assert!(g.st.object(id).goaded.contains(&A));
            }
            for id in [plain, third] {
                assert!(g.st.object(id).goaded.is_empty());
            }
        }
        assert_eq!(s.st.state_hash(), restored.st.state_hash());
    }
}

#[test]
fn the_host_filter_requires_equipment_and_a_player_damage_event() {
    for bad in [
        WATCH
            .replace(" Equipment", "")
            .replace("K:Reconfigure:1\n", ""),
        WATCH.replace("EquippedBy", "EnchantedBy"),
        WATCH.replace("CombatDamage$ True", "CombatDamage$ False"),
        WATCH.replace("ValidTarget$ Player", "ValidTarget$ Creature"),
        WATCH.replace("Player.TriggeredTarget", "Player.TriggeredSource"),
        WATCH.replace(
            "Player.TriggeredTarget",
            "Player.TriggeredTarget | ValidTgts$ Player",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
