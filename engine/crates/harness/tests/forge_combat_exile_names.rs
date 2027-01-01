//! D-2618. One choice among the creatures in the original blocking event.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Veil Spear";
const SPEAR:&str="Name:Test Veil Spear
ManaCost:0
Types:Artifact Equipment
K:Flash
S:Mode$ Continuous | AffectedDefined$ Equipped | Affected$ Creature | AddPower$ 1 | AddToughness$ 1
T:Mode$ Blocks | ValidCard$ Card.EquippedBy | ValidBlocked$ Creature | Execute$ WhenGuard | OptionalDecider$ You
T:Mode$ AttackerBlocked | ValidCard$ Card.EquippedBy | ValidBlocker$ Creature | Execute$ WhenCharge | OptionalDecider$ You | Secondary$ True
SVar:WhenGuard:DB$ ChooseCard | DefinedCards$ TriggeredAttackers | SubAbility$ SetAside
SVar:WhenCharge:DB$ ChooseCard | DefinedCards$ TriggeredBlockers | SubAbility$ SetAside
SVar:SetAside:DB$ ChangeZone | Defined$ ChosenCard | Origin$ Battlefield | Destination$ Exile | RememberChanged$ True
S:Mode$ CantBeCast | ValidCard$ Card.nonLand+sharesNameWith Remembered.ExiledWithSource | Caster$ Opponent
T:Mode$ ChangesZone | Origin$ Exile | Destination$ Any | Static$ True | ValidCard$ Card.IsRemembered+ExiledWithSource | Execute$ Forget
SVar:Forget:DB$ Pump | ForgetObjects$ TriggeredCard
T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Battlefield | Destination$ Any | Execute$ Clear | Static$ True | Secondary$ True
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
K:Equip:1
Oracle:Text.";
const FOX: &str =
    "Name:Test Veil Fox\nManaCost:0\nTypes:Creature Fox\nPT:1/1\nK:Shroud\nK:Flash\nOracle:Text.";
const BIRD: &str =
    "Name:Test Veil Bird\nManaCost:0\nTypes:Creature Bird\nPT:2/1\nK:Flash\nOracle:Text.";
const GUARD: &str = "Name:Test Veil Guard\nManaCost:2\nTypes:Creature Soldier\nPT:2/4\nOracle:";
const EXTRA: &str = "Name:Test Veil Wall\nManaCost:1\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ Creature.YouCtrl | CanBlockAmount$ 1\nOracle:Text.";
const BOUNCE: &str = "Name:Test Veil Gust\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Permanent | Origin$ Battlefield | Destination$ Hand\nOracle:Text.";
const PULL: &str = "Name:Test Veil Delver\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Card.faceUp | Origin$ Exile | ChangeNum$ 1 | Destination$ Graveyard\nOracle:Text.";
const STEAL: &str = "Name:Test Veil Theft\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Permanent\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SPEAR, FOX, BIRD, GUARD, EXTRA, BOUNCE, PULL, STEAL], &[]),
        2618,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B] {
        sc.library(p, "Island", 10);
        sc.cards(
            p,
            Hand,
            &[
                "Test Veil Fox",
                "Test Veil Bird",
                "Test Veil Gust",
                "Test Veil Delver",
                "Test Veil Theft",
            ],
        );
    }
    sc
}
fn attack(s: &mut Script, attacker: ObjectId) {
    s.pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker,
            defender: B,
        }
    });
}
fn block(s: &mut Script, blocker: ObjectId, attacker: ObjectId) {
    s.pick("block", |_, o| {
        *o == OptionDesc::Block { blocker, attacker }
    });
}
fn combat(on_attack: bool) -> (Script, ObjectId, ObjectId, ObjectId) {
    combat_with_fox(on_attack, false)
}
fn combat_with_fox(on_attack: bool, token: bool) -> (Script, ObjectId, ObjectId, ObjectId) {
    let mut sc = scene();
    let (player, rival) = if on_attack { (A, B) } else { (B, A) };
    let source = sc.card(player, Battlefield, NAME);
    let guard = sc.card(player, Battlefield, "Test Veil Guard");
    sc.attach(source, guard);
    let fox = sc.card(rival, Battlefield, "Test Veil Fox");
    sc.st.objects.get_mut(&fox).unwrap().is_token = token;
    let bird = sc.card(rival, Battlefield, "Test Veil Bird");
    if !on_attack {
        sc.card(player, Battlefield, "Test Veil Wall");
    }
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ").to_lowercase();
    assert!(
        text.contains("one or more") && text.contains("exile one") && text.contains("can't cast"),
        "{text}"
    );
    s.pass_all();
    if on_attack {
        attack(&mut s, guard);
        s.pass_all();
        block(&mut s, fox, guard);
        block(&mut s, bird, guard);
    } else {
        attack(&mut s, fox);
        attack(&mut s, bird);
        s.pass_all();
        block(&mut s, guard, fox);
        block(&mut s, guard, bird);
    }
    assert_eq!(s.st.stack.len(), 1);
    (s, source, fox, bird)
}
fn choose(s: &mut Script, id: ObjectId) {
    assert_eq!(s.kind(), ChoiceKind::ChooseToExile);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
    s.pick("exile", |_, o| *o == OptionDesc::Card { card: id });
}
#[test]
fn one_trigger_in_each_direction_survives_a_reload_and_can_exile_a_shrouded_creature() {
    for attacking in [true, false] {
        let (mut s, _, fox, bird) = combat(attacking);
        let controller = if attacking { A } else { B };
        let opponent = if attacking { B } else { A };
        s.pass_all();
        assert_eq!(s.who(), controller);
        assert_eq!(s.options().len(), 2);
        assert!(s.options().contains(&OptionDesc::Card { card: bird }));
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            choose(g, fox);
            assert!(g.find(opponent, Exile, "Test Veil Fox").is_some());
            assert!(g.st.still_there(bird));
            for p in [A, B] {
                assert_eq!(g.who(), p);
                assert_eq!(g.can_cast("Test Veil Fox"), p == controller);
                assert!(g.can_cast("Test Veil Bird"));
                if p == A {
                    g.pass();
                }
            }
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn remove_one_combatant_before_resolution_or_decline() {
    for decline in [true, false] {
        let (mut s, _, fox, bird) = combat(true);
        s.cast("Test Veil Gust")
            .target_object(bird)
            .pass_all()
            .pass_all();
        assert_eq!(s.options(), [OptionDesc::Card { card: fox }]);
        if decline {
            s.respond(Response::Pick(vec![]));
        } else {
            choose(&mut s, fox);
        }
        assert_eq!(s.st.still_there(fox), decline);
        s.pass();
        assert_eq!(s.can_cast("Test Veil Fox"), decline);
        assert!(s.can_cast("Test Veil Bird"));
    }
}
#[test]
fn returning_the_equipment_before_or_after_resolution_never_reuses_the_link() {
    for before in [true, false] {
        let (mut s, source, fox, _) = combat(true);
        if !before {
            s.pass_all();
            choose(&mut s, fox);
        }
        s.cast("Test Veil Gust").target_object(source).pass_all();
        s.cast(NAME).pass_all();
        assert_ne!(s.find(A, Battlefield, NAME).unwrap(), source);
        if before {
            s.pass_all();
            choose(&mut s, fox);
        }
        assert!(s.find(B, Exile, "Test Veil Fox").is_some());
        s.pass();
        assert!(s.can_cast("Test Veil Fox"));
    }
}
#[test]
fn the_prohibition_follows_control_and_ends_when_the_linked_card_moves() {
    let (mut s, gear, fox, _) = combat(true);
    s.pass_all();
    choose(&mut s, fox);
    s.pass();
    assert!(!s.can_cast("Test Veil Fox"));
    s.cast("Test Veil Theft").target_object(gear).pass_all();
    assert_eq!(s.who(), A);
    assert!(!s.can_cast("Test Veil Fox"));
    s.pass();
    assert!(s.can_cast("Test Veil Fox"));
    let id = s.find(B, Exile, "Test Veil Fox").unwrap();
    s.cast("Test Veil Delver").target_object(id).pass_all();
    assert_eq!(s.who(), A);
    assert!(s.can_cast("Test Veil Fox"));
}
#[test]
fn both_branches_cleanup_and_the_complete_name_condition_are_required() {
    assert!(forge_test_blockers(SPEAR).is_empty());
    for bad in [
        SPEAR.replace("TriggeredBlockers", "TriggeredAttackers"),
        SPEAR.replace("OptionalDecider$ You", "OptionalDecider$ Opponent"),
        SPEAR.replace("RememberChanged$ True", "RememberChanged$ False"),
        SPEAR.replace("ForgetObjects$ TriggeredCard", "ForgetObjects$ Self"),
        SPEAR.replace("Caster$ Opponent", "Caster$ You"),
        SPEAR.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn exiling_a_token_never_restricts_a_spell_of_the_same_name() {
    let (mut s, _, fox, _) = combat_with_fox(true, true);
    s.pass_all();
    choose(&mut s, fox);
    assert!(!s.st.still_there(fox));
    assert!(s.find(B, Exile, "Test Veil Fox").is_none());
    s.pass();
    assert!(s.can_cast("Test Veil Fox"));
}
