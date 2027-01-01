//! D-732. See docs/rules-notes/d732-player-targets.md.
use card_model::{CardType, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, layers::chars, mana::ManaType,
    stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Copper Sailor";
const SOURCE: &str = "Name:Test Copper Sailor\nManaCost:0\nTypes:Creature Human Pirate\nPT:2/2\n\
T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Any | Destination$ Battlefield | TriggerZones$ Battlefield | Execute$ Trade | TriggerDescription$ Text.\n\
SVar:Trade:DB$ Animate | RemoveAllAbilities$ True | Types$ Artifact,Treasure | Duration$ AsLongAsInPlay | Abilities$ Sell | RemoveCardTypes$ True | ValidTgts$ Artifact.Other,Creature.Other | TargetMin$ 0 | TargetMax$ Each | TargetsForEachPlayer$ True\n\
SVar:Each:PlayerCountPlayers$Amount\nSVar:Sell:AB$ Mana | Cost$ T Sac<1/CARDNAME/this artifact> | Produced$ Any | SpellDescription$ Add one mana of any color.\nOracle:When this creature enters, for each player, choose up to one other target artifact or creature that player controls. For as long as this creature remains on the battlefield, the chosen permanents become Treasure artifacts with \"{T}, Sacrifice this artifact: Add one mana of any color\" and lose all other abilities.";
const GEM: &str = "Name:Test Glass Gem\nManaCost:1\nTypes:Artifact Treasure\nOracle:";
const FOX: &str = "Name:Test Glass Fox\nManaCost:2\nTypes:Creature Fox\nPT:2/2\nOracle:";
const GOLD: &str = "Name:Test Glass Coin\nManaCost:1\nTypes:Artifact Food\nOracle:";
const TAKE: &str = "Name:Test Glass Claim\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Gain control of target creature.";
const KILL: &str = "Name:Test Glass Arrow\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Destroy target creature.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SOURCE, GEM, FOX, GOLD, TAKE, KILL], &[]),
        732,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 7);
    }
    sc.cards(A, Hand, &[NAME, "Test Glass Arrow", "Test Glass Claim"]);
    sc.card(B, Hand, "Test Glass Claim");
    sc
}
fn target(id: ObjectId) -> OptionDesc {
    OptionDesc::Target {
        target: Target::Object(id),
    }
}
#[test]
fn choose_for_each_player_including_you_then_recheck_corresponding_controllers() {
    let mut sc = scene();
    let mine = sc.card(A, Battlefield, "Test Glass Fox");
    let his = sc.card(B, Battlefield, "Test Glass Fox");
    let last = sc.card(C, Battlefield, "Test Glass Coin");
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        words.contains("each player")
            && words.contains("other target artifact or creature")
            && words.contains("remains on the battlefield, the chosen permanents"),
        "{words}"
    );
    s.cast(NAME).pass_all();
    assert_eq!(s.options(), [target(mine)]);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
    s.target_object(mine);
    assert_eq!(s.options(), [target(his)]);
    let mut g = Script::new(load_json(&save_json(&s.st)).unwrap());
    for s in [&mut s, &mut g] {
        s.target_object(his);
        assert_eq!(s.options(), [target(last)]);
        s.target_object(last);
        s.cast("Test Glass Claim")
            .target_object(his)
            .pass_all()
            .pass_all();
        assert!(chars(&s.st, his).is(CardType::Creature));
        for id in [mine, last] {
            assert!(chars(&s.st, id).has_subtype("Treasure"));
        }
        let source = s.find(A, Battlefield, NAME).unwrap();
        assert_eq!(
            s.st.continuous
                .iter()
                .filter(|e| e.source == source && e.affected.len() == 2)
                .count(),
            1
        );
        s.tap("Test Glass Fox", ManaType::Blue);
        assert!(!s.st.objects.contains_key(&mine));
        s.cast("Test Glass Arrow").target_object(source).pass_all();
        assert!(chars(&s.st, last).has_subtype("Food"));
    }
    assert_eq!(s.st.state_hash(), g.st.state_hash());
}
#[test]
fn changing_control_of_the_source_does_not_end_the_duration_but_leaving_does() {
    for early in [true, false] {
        let mut sc = scene();
        sc.card(A, Battlefield, "Test Glass Coin");
        let fox = sc.card(B, Battlefield, "Test Glass Fox");
        let mut s = Script::new(sc.build());
        s.cast(NAME)
            .pass_all()
            .respond(Response::Pick(vec![]))
            .target_object(fox);
        let source = s.find(A, Battlefield, NAME).unwrap();
        if !early {
            s.pass_all()
                .pass()
                .cast("Test Glass Claim")
                .target_object(source)
                .pass_all();
            assert_eq!(chars(&s.st, source).controller, B);
            assert!(chars(&s.st, fox).has_subtype("Treasure"));
        }
        s.cast("Test Glass Arrow").target_object(source).pass_all();
        if early {
            s.pass_all();
        }
        assert!(chars(&s.st, fox).is(CardType::Creature));
        assert!(!chars(&s.st, fox).has_subtype("Treasure"));
    }
}
#[test]
fn other_group_bounds_stay_blocked() {
    for bad in [
        SOURCE.replace("TargetMin$ 0", "TargetMin$ Each"),
        SOURCE.replace("TargetsForEachPlayer$ True", "TargetsForEachPlayer$ False"),
        SOURCE.replace("AsLongAsInPlay", "AsLongAsControl"),
        SOURCE.replace("PlayerCountPlayers", "PlayerCountOpponents"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
