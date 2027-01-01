//! D-1694. See docs/rules-notes/d1694-opponent-copies.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, layers::chars,
    player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);

const FOX: &str = "Name:Test Rally Fox\nManaCost:0\nTypes:Creature Fox\nPT:2/3\nK:Haste\n\
    T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Rise | TriggerDescription$ Text.\n\
    SVar:Rise:DB$ Pump | NumAtt$ +X\nSVar:X:Count$Valid Creature.YouCtrl\n\
    T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self+!token | Execute$ Friends | TriggerDescription$ Text.\n\
    SVar:Friends:DB$ CopyPermanent | Defined$ TriggeredCardLKICopy | Controller$ Opponent | RememberTokens$ True | SubAbility$ Rally\n\
    SVar:Rally:DB$ Goad | Defined$ Remembered | Duration$ Permanent | SubAbility$ Finish\n\
    SVar:Finish:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const DOUBLE: &str = "Name:Test Twin Trails\nManaCost:0\nTypes:Artifact\n\
    R:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | ReplaceWith$ Extra | Description$ Text.\n\
    SVar:Extra:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
const BREAK: &str = "Name:Test Disband\nManaCost:0\nTypes:Instant\n\
    A:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Reprise\nManaCost:0\nTypes:Instant\n\
    A:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn entered(double: bool) -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[FOX, DOUBLE, BREAK, COPY], &[]),
        1694,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Hand, &["Test Rally Fox", "Test Disband", "Test Reprise"]);
    if double {
        sc.card(C, Battlefield, "Test Twin Trails");
    }
    let mut s = Script::new(sc.build());
    s.cast("Test Rally Fox").pay().pass_all();
    let original = s.find(A, Battlefield, "Test Rally Fox").unwrap();
    let text = rules_text(s.st.card_def(original)).join(" ");
    assert!(
        text.contains("each opponent creates") && text.contains("goaded for the rest of the game"),
        "{text}"
    );
    (s, original)
}

fn tokens(s: &Script, owner: PlayerId) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| {
            let o = s.st.object(id);
            o.is_token && o.owner == owner
        })
        .collect()
}

#[test]
fn cr_608_2h_copies_from_last_known_values_with_per_creator_replacements() {
    let (mut s, original) = entered(true);
    s.cast("Test Disband")
        .target_object(original)
        .pay()
        .pass_all();
    assert!(!s.st.still_there(original));
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut replay] {
        game.pass_all();
        assert_eq!(tokens(game, A).len(), 0);
        assert_eq!(tokens(game, B).len(), 1);
        assert_eq!(tokens(game, C).len(), 2);
        let view = player_view(&game.st, B);
        for owner in [B, C] {
            for id in tokens(game, owner) {
                assert_eq!(game.name(id), "Test Rally Fox");
                let copy = view.battlefield.iter().find(|o| o.id == id).unwrap();
                assert_eq!(copy.controller, owner);
                assert_eq!(copy.goaded, [A]);
            }
        }
        let exemplar = tokens(game, B)[0];
        game.cast("Test Reprise")
            .target_object(exemplar)
            .pay()
            .pass_all();
        let fresh = tokens(game, A)[0];
        assert!(
            player_view(&game.st, A)
                .battlefield
                .iter()
                .find(|o| o.id == fresh)
                .unwrap()
                .goaded
                .is_empty()
        );
        assert!(
            game.st.stack.is_empty(),
            "tokens do not retrigger the copy ability"
        );
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}

#[test]
fn cr_701_15b_goad_survives_the_next_turn_of_the_player_who_goaded() {
    let (mut s, original) = entered(false);
    s.pass_all();
    s.cast("Test Disband")
        .target_object(original)
        .pay()
        .pass_all();
    for (owner, defender) in [(B, C), (C, B), (B, C)] {
        for _ in 0..50 {
            match s.kind() {
                ChoiceKind::DeclareAttackers if s.who() == owner => break,
                ChoiceKind::DeclareBlockers | ChoiceKind::DeclareAttackers => {
                    s.respond(Response::Pick(Vec::new()));
                }
                _ => {
                    s.pass_all();
                }
            }
        }
        let attacker = tokens(&s, owner)[0];
        assert_eq!(s.options(), &[OptionDesc::Attack { attacker, defender }]);
        assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
        s.respond(Response::Pick(vec![0])).pass_all();
        assert_eq!(chars(&s.st, attacker).power, Some(3));
    }
}

#[test]
fn reject_recursive_creation_and_unmodeled_durations_or_sets() {
    for bad in [
        FOX.replace("+!token", ""),
        FOX.replace("RememberTokens$ True", "RememberTokens$ False"),
        FOX.replace("Defined$ Remembered", "Defined$ Self"),
        FOX.replace("Duration$ Permanent", "Duration$ UntilEndOfTurn"),
        FOX.replace("ClearRemembered$ True", "ClearRemembered$ False"),
        FOX.replace("Controller$ Opponent", "Controller$ Each"),
        FOX.replace(
            "Controller$ Opponent",
            "Controller$ Opponent | NumCopies$ 3",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
