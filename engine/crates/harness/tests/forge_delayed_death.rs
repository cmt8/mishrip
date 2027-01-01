//! D-276. Follow one particular battlefield object through its death.
//! See docs/rules-notes/d276-delayed-death.md. All fixtures are invented.
use card_model::describe::rules_text;
use engine_core::{GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FINCH: &str = "Name:Test Blue Finch\nManaCost:1\nTypes:Creature Bird\nPT:1/2\nOracle:";
const PING: &str = "Name:Test Dart\nManaCost:0\nTypes:Instant\n\
    A:SP$ DealDamage | NumDmg$ 2 | ValidTgts$ Creature | SubAbility$ Wait | SpellDescription$ Text.\n\
    SVar:Wait:DB$ DelayedTrigger | Mode$ ChangesZone | RememberObjects$ Targeted | ValidCard$ Card.IsTriggerRemembered | Origin$ Battlefield | Destination$ Graveyard | ThisTurn$ True | Execute$ Burn\n\
    SVar:Burn:DB$ DealDamage | Defined$ TriggeredCardController | NumDmg$ 3\nOracle:Text.";
const WATCH: &str = "Name:Test Wake\nManaCost:0\nTypes:Instant\n\
    A:SP$ DelayedTrigger | ValidTgts$ Creature | Mode$ ChangesZone | RememberObjects$ Targeted | ValidCard$ Card.IsTriggerRemembered | Origin$ Battlefield | Destination$ Graveyard | ThisTurn$ True | Execute$ Raise | SpellDescription$ Text.\n\
    SVar:Raise:DB$ ChangeZone | Defined$ DelayTriggerRemembered | Origin$ Graveyard | Destination$ Battlefield\nOracle:Text.";
const KILL: &str = "Name:Test Fall\nManaCost:0\nTypes:Instant\n\
    A:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Take\nManaCost:0\nTypes:Instant\n\
    A:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn setup(cards: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(cards, &[]),
        276,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc
}

#[test]
fn a_lethal_hit_creates_a_trigger_before_state_based_actions() {
    let mut sc = setup(&[FINCH, PING]);
    let spell = sc.card(A, Zone::Hand, "Test Dart");
    let id = sc.card(B, Zone::Battlefield, "Test Blue Finch");
    let mut s = Script::new(sc.build());
    assert!(rules_text(s.st.card_def(spell))[0].contains("when that creature dies this turn"));
    s.cast("Test Dart").target_object(id).pass_all();
    assert!(s.find(B, Zone::Graveyard, "Test Blue Finch").is_some());
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.player(B).life, 20);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pass_all();
    assert_eq!(s.st.player(B).life, 17);
    assert!(s.st.stack.is_empty());
}

#[test]
fn last_controller_is_not_fixed_by_the_first_spell() {
    let big = FINCH.replace("1/2", "1/4");
    let mut sc = setup(&[&big, PING, TAKE, KILL]);
    sc.cards(A, Zone::Hand, &["Test Dart", "Test Take", "Test Fall"]);
    let id = sc.card(B, Zone::Battlefield, "Test Blue Finch");
    let mut s = Script::new(sc.build());
    s.cast("Test Dart").target_object(id).pass_all();
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.cast("Test Take").target_object(id).pass_all();
    s.cast("Test Fall").target_object(id).pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 17);
    assert_eq!(s.st.player(B).life, 20);
}

#[test]
fn only_the_selected_permanent_returns_under_the_specified_control() {
    for gain in [false, true] {
        let card = if gain {
            WATCH
                .replace(
                    "Destination$ Battlefield",
                    "Destination$ Battlefield | GainControl$ True",
                )
                .replace(
                    "Oracle:Text.",
                    "Oracle:Return it to the battlefield under your control.",
                )
        } else {
            WATCH.to_owned()
        };
        let mut sc = setup(&[FINCH, &card, KILL]);
        sc.cards(A, Zone::Hand, &["Test Wake", "Test Fall", "Test Fall"]);
        let watched = sc.card(B, Zone::Battlefield, "Test Blue Finch");
        let unrelated = sc.card(B, Zone::Battlefield, "Test Blue Finch");
        let mut s = Script::new(sc.build());
        s.cast("Test Wake").target_object(watched).pass_all();
        s.cast("Test Fall").target_object(unrelated).pass_all();
        assert!(s.st.stack.is_empty());
        s.cast("Test Fall").target_object(watched).pass_all();
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        let returned = s.find(B, Zone::Battlefield, "Test Blue Finch").unwrap();
        assert_ne!(returned, watched);
        assert_eq!(s.st.object(returned).controller, if gain { A } else { B });
        assert!(s.find(B, Zone::Graveyard, "Test Blue Finch").is_some());
    }
}

#[test]
fn the_graveyard_object_must_still_be_present() {
    let take = "Name:Test Snatch\nManaCost:0\nTypes:Instant\n\
        A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Creature | TgtZone$ Graveyard | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = setup(&[FINCH, WATCH, KILL, take]);
    sc.cards(A, Zone::Hand, &["Test Wake", "Test Fall", "Test Snatch"]);
    let id = sc.card(B, Zone::Battlefield, "Test Blue Finch");
    let mut s = Script::new(sc.build());
    s.cast("Test Wake").target_object(id).pass_all();
    s.cast("Test Fall").target_object(id).pass_all();
    let corpse = s.find(B, Zone::Graveyard, "Test Blue Finch").unwrap();
    s.cast("Test Snatch").target_object(corpse).pass_all();
    s.pass_all();
    assert!(s.find(B, Zone::Exile, "Test Blue Finch").is_some());
    assert!(s.find(B, Zone::Battlefield, "Test Blue Finch").is_none());
}

#[test]
fn exile_instead_of_death_and_cleanup_prevent_the_trigger() {
    let scorch = "Name:Test Ash\nManaCost:0\nTypes:Instant\n\
        A:SP$ DealDamage | NumDmg$ 2 | ValidTgts$ Creature | ReplaceDyingDefined$ Targeted | SpellDescription$ Text.\nOracle:Text.";
    for later in [false, true] {
        let mut sc = setup(&[FINCH, WATCH, KILL, scorch]);
        sc.turn(A, Step::End);
        sc.cards(A, Zone::Hand, &["Test Wake", "Test Fall", "Test Ash"]);
        let id = sc.card(B, Zone::Battlefield, "Test Blue Finch");
        let mut s = Script::new(sc.build());
        s.cast("Test Wake").target_object(id).pass_all();
        if later {
            s.pass_all();
            assert_eq!(s.st.turn.active, B);
            s.pass().cast("Test Fall").target_object(id).pass_all();
            assert!(s.find(B, Zone::Graveyard, "Test Blue Finch").is_some());
        } else {
            s.cast("Test Ash").target_object(id).pass_all();
            assert!(s.find(B, Zone::Exile, "Test Blue Finch").is_some());
        }
        assert!(s.st.stack.is_empty());
    }
}

#[test]
fn refuse_a_different_event_duration_or_ambiguous_object() {
    for bad in [
        WATCH.replace("ThisTurn$ True", "ThisTurn$ False"),
        WATCH.replace("Card.IsTriggerRemembered", "Card.Self"),
        WATCH.replace("RememberObjects$ Targeted", "RememberObjects$ Self"),
        WATCH.replace("Destination$ Graveyard", "Destination$ Exile"),
        WATCH.replace("Origin$ Battlefield", "Origin$ Hand"),
        WATCH.replace(
            "ValidTgts$ Creature",
            "ValidTgts$ Creature | TargetMin$ 2 | TargetMax$ 2",
        ),
        WATCH.replace("ValidTgts$ Creature", "ValidTgts$ Player"),
        WATCH.replace("ThisTurn$ True", "ThisTurn$ True | Unknown$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2622. The source, independent of the creature it fights.
const STATUE:&str="Name:Test Glass Sentinel
ManaCost:2
Types:Artifact Creature Golem
PT:1/3
K:Defender
A:AB$ Fight | Cost$ 1 | Defined$ Self | ValidTgts$ Creature.YouCtrl+Other | SubAbility$ Until
SVar:Until:DB$ DelayedTrigger | Mode$ ChangesZone | RememberObjects$ Self | ValidCard$ Card.IsTriggerRemembered | Origin$ Battlefield | Destination$ Graveyard | ThisTurn$ True | Execute$ Rise
SVar:Rise:DB$ ChangeZone | Defined$ DelayTriggerRemembered | Origin$ Graveyard | Destination$ Battlefield | Transformed$ True | GainControl$ True
AlternateMode:DoubleFaced
Oracle:This creature fights another target creature you control. When this creature dies this turn, return it transformed under your control.

ALTERNATE

Name:Test Glass Palace
ManaCost:no cost
Types:Land
A:AB$ Mana | Cost$ T | Produced$ Any | Amount$ 2
Oracle:Text.";
const STAG: &str = "Name:Test Silver Stag\nManaCost:3\nTypes:Creature Elk\nPT:4/4\nOracle:";
const SNATCH: &str = "Name:Test Ember Hand\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Creature | TgtZone$ Graveyard\nOracle:Text.";
fn fight(lethal: bool) -> (Script, engine_core::ObjectId, engine_core::ObjectId) {
    let mut sc = setup(&[STATUE, FINCH, STAG, KILL, TAKE, SNATCH]);
    sc.cards(
        A,
        Zone::Hand,
        &["Test Fall", "Test Fall", "Test Ember Hand"],
    );
    sc.card(B, Zone::Hand, "Test Take");
    sc.card(A, Zone::Battlefield, "Forest");
    let src = sc.card(A, Zone::Battlefield, "Test Glass Sentinel");
    let target = sc.card(
        A,
        Zone::Battlefield,
        if lethal {
            "Test Silver Stag"
        } else {
            "Test Blue Finch"
        },
    );
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(src)).join(" ").to_lowercase();
    assert!(
        text.contains("dies this turn")
            && text.contains("transformed")
            && text.contains("under your control"),
        "{text}"
    );
    s.activate("Test Glass Sentinel")
        .target_object(target)
        .pay();
    (s, src, target)
}
#[test]
fn fight_lethal_creates_the_trigger_before_dying_and_the_graveyard_card_is_required() {
    for remove in [true, false] {
        let (mut s, _, target) = fight(true);
        s.pass_all();
        assert_eq!(s.st.object(target).damage_marked, 1);
        let dead = s.find(A, Zone::Graveyard, "Test Glass Sentinel").unwrap();
        assert_eq!(s.st.stack.len(), 1);
        if remove {
            s.cast("Test Ember Hand").target_object(dead).pass_all();
        }
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            assert_eq!(
                g.find(A, Zone::Battlefield, "Test Glass Palace").is_some(),
                !remove
            );
            assert_eq!(
                g.find(A, Zone::Exile, "Test Glass Sentinel").is_some(),
                remove
            );
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn the_fight_controller_receives_the_source_even_if_control_changes_before_death() {
    let (mut s, src, _) = fight(false);
    s.pass_all();
    assert_eq!(s.st.delayed.len(), 1);
    assert_eq!(s.st.delayed[0].objects, [src]);
    s.pass().cast("Test Take").target_object(src).pass_all();
    assert_eq!(engine_core::layers::controller_of(&s.st, src), B);
    s.cast("Test Fall").target_object(src).pass_all();
    assert_eq!(s.st.stack[0].controller, A);
    s.pass_all();
    let back = s.find(A, Zone::Battlefield, "Test Glass Palace").unwrap();
    assert_eq!(engine_core::layers::controller_of(&s.st, back), A);
    assert_eq!(s.st.object(back).face, 1);
}
#[test]
fn losing_either_creature_before_resolution_prevents_this_return() {
    for kill_first in [true, false] {
        let (mut s, src, target) = fight(true);
        s.cast("Test Fall")
            .target_object(if kill_first { src } else { target })
            .pass_all()
            .pass_all();
        assert!(s.st.stack.is_empty());
        if !kill_first {
            s.cast("Test Fall").target_object(src).pass_all();
        }
        assert!(s.st.stack.is_empty());
        assert!(s.find(A, Zone::Graveyard, "Test Glass Sentinel").is_some());
    }
}

// D-2631. A creature of any owner may be the target. Its
// destination must be the activating player's graveyard.
const SHIELD: &str = "Name:Test Watchful Scout\nManaCost:1\nTypes:Creature Human Scout\nPT:2/2\n\
A:AB$ Effect | Cost$ Sac<1/CARDNAME> | ValidTgts$ Creature | Triggers$ Watch | ForgetOnMoved$ Graveyard | RememberObjects$ Targeted | SpellDescription$ Text.\n\
SVar:Watch:Mode$ ChangesZone | Origin$ Battlefield | ValidCard$ Creature.IsRemembered+YouOwn | Destination$ Graveyard | Execute$ Rescue\n\
SVar:Rescue:DB$ ChangeZone | Defined$ Remembered | Origin$ Graveyard | Destination$ Battlefield\nOracle:Text.";
const SCOUT: &str = "Test Watchful Scout";
#[test]
fn cr_400_3_check_the_owners_graveyard_even_after_control_changes() {
    for (owner, stolen) in [(A, false), (A, true), (B, false), (B, true)] {
        let mut sc = setup(&[FINCH, SHIELD, TAKE, KILL]);
        let scout = sc.card(A, Zone::Battlefield, SCOUT);
        let bird = sc.card(owner, Zone::Battlefield, "Test Blue Finch");
        sc.card(if owner == A { B } else { A }, Zone::Hand, "Test Take");
        sc.cards(A, Zone::Hand, &["Test Fall", "Test Fall"]);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(scout)).join(" ");
        assert!(
            text.matches("target creature").count() == 1
                && text.contains("that creature is put into your graveyard this turn")
                && text.contains("return that card to the battlefield"),
            "{text}"
        );
        s.activate(SCOUT).target_object(bird).pay().pass_all();
        assert!(s.find(A, Zone::Graveyard, SCOUT).is_some());
        if stolen {
            if owner == A {
                s.pass();
            }
            s.cast("Test Take").target_object(bird).pass_all();
            assert_ne!(engine_core::layers::controller_of(&s.st, bird), owner);
        }
        s.cast("Test Fall").target_object(bird).pass_all();
        assert!(s.find(owner, Zone::Graveyard, "Test Blue Finch").is_some());
        assert_eq!(s.st.stack.len(), usize::from(owner == A));
        if owner == A {
            assert_eq!(s.st.stack[0].controller, A);
            let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
            for game in [&mut s, &mut saved] {
                game.pass_all();
                let new = game.find(A, Zone::Battlefield, "Test Blue Finch").unwrap();
                assert_ne!(new, bird);
                assert_eq!(engine_core::layers::controller_of(&game.st, new), A);
                game.cast("Test Fall").target_object(new).pass_all();
                assert!(game.st.stack.is_empty());
            }
            assert_eq!(s.st.state_hash(), saved.st.state_hash());
        }
    }
}

#[test]
fn cr_603_7a_self_sacrifice_or_a_response_can_make_the_only_target_illegal() {
    for target_self in [false, true] {
        let mut sc = setup(&[SHIELD, FINCH, KILL]);
        let scout = sc.card(A, Zone::Battlefield, SCOUT);
        let bird = sc.card(A, Zone::Battlefield, "Test Blue Finch");
        sc.card(A, Zone::Hand, "Test Fall");
        let mut s = Script::new(sc.build());
        s.activate(SCOUT)
            .target_object(if target_self { scout } else { bird })
            .pay();
        assert!(s.find(A, Zone::Graveyard, SCOUT).is_some());
        if !target_self {
            s.cast("Test Fall").target_object(bird).pass_all();
        }
        s.pass_all();
        assert!(s.st.delayed.is_empty() && s.st.stack.is_empty());
        assert!(s.find(A, Zone::Graveyard, SCOUT).is_some());
        assert_eq!(
            s.find(A, Zone::Battlefield, "Test Blue Finch").is_some(),
            target_self
        );
    }
}
#[test]
fn replacement_cleanup_and_removing_the_new_graveyard_object_each_stop_a_return() {
    let scorch = "Name:Test Cinders\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | NumDmg$ 2 | ValidTgts$ Creature | ReplaceDyingDefined$ Targeted | SpellDescription$ Text.\nOracle:Text.";
    for when in ["replace", "cleanup", "response"] {
        let mut sc = setup(&[SHIELD, FINCH, KILL, SNATCH, scorch]);
        sc.turn(A, Step::End);
        sc.card(A, Zone::Battlefield, SCOUT);
        let bird = sc.card(A, Zone::Battlefield, "Test Blue Finch");
        sc.cards(
            A,
            Zone::Hand,
            &["Test Fall", "Test Cinders", "Test Ember Hand"],
        );
        let mut s = Script::new(sc.build());
        s.activate(SCOUT).target_object(bird).pay().pass_all();
        assert_eq!(s.st.delayed.len(), 1);
        if when == "replace" {
            s.cast("Test Cinders").target_object(bird).pass_all();
        } else {
            if when == "cleanup" {
                s.pass_all();
                assert_eq!(s.st.turn.active, B);
                s.pass();
            }
            s.cast("Test Fall").target_object(bird).pass_all();
            if when == "response" {
                assert_eq!(s.st.stack.len(), 1);
                let card = s.find(A, Zone::Graveyard, "Test Blue Finch").unwrap();
                s.cast("Test Ember Hand")
                    .target_object(card)
                    .pass_all()
                    .pass_all();
            }
        }
        assert!(s.st.stack.is_empty());
        assert!(
            s.find(
                A,
                if when == "cleanup" {
                    Zone::Graveyard
                } else {
                    Zone::Exile
                },
                "Test Blue Finch"
            )
            .is_some()
        );
    }
}
#[test]
fn cr_731_3c_one_trigger_returns_the_remaining_components_after_mutation() {
    let mutant = "Name:Test Crowned Finch\nManaCost:3\nTypes:Creature Bird\nPT:2/3\nK:Mutate:1\nOracle:Text.";
    for remove in [false, true] {
        let mut sc = setup(&[SHIELD, FINCH, KILL, SNATCH, mutant]);
        sc.card(A, Zone::Battlefield, SCOUT);
        sc.card(A, Zone::Battlefield, "Forest");
        let id = sc.card(A, Zone::Battlefield, "Test Blue Finch");
        sc.cards(
            A,
            Zone::Hand,
            &["Test Fall", "Test Crowned Finch", "Test Ember Hand"],
        );
        let mut s = Script::new(sc.build());
        s.activate(SCOUT).target_object(id).pay().pass_all();
        s.cast_with("Test Crowned Finch")
            .target_object(id)
            .pay()
            .pass_all();
        s.pick("place the mutant on top", |_, o| {
            *o == engine_core::OptionDesc::Mutate { above: true }
        });
        s.cast("Test Fall")
            .target_object(id)
            .pass_all()
            .respond(engine_core::Response::Order(vec![1, 0]))
            .keep_graveyard_order();
        assert_eq!(s.st.stack.len(), 1);
        if remove {
            let top = s.find(A, Zone::Graveyard, "Test Crowned Finch").unwrap();
            s.cast("Test Ember Hand").target_object(top).pass_all();
        }
        s.pass_all();
        assert!(s.find(A, Zone::Battlefield, "Test Blue Finch").is_some());
        assert!(
            s.find(
                A,
                if remove {
                    Zone::Exile
                } else {
                    Zone::Battlefield
                },
                "Test Crowned Finch"
            )
            .is_some()
        );
    }
}
#[test]
fn cr_800_4a_a_departing_controller_takes_the_pending_return_with_them() {
    const C: PlayerId = PlayerId(2);
    let drain = "Name:Test Drain\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | LifeAmount$ 2 | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::free_for_all(3),
        forge_test_catalog(&[SHIELD, FINCH, KILL, drain], &[]),
        2631,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.life(A, 1);
    sc.card(A, Zone::Battlefield, SCOUT);
    sc.card(A, Zone::Hand, "Test Fall");
    sc.card(B, Zone::Hand, "Test Drain");
    let bird = sc.card(A, Zone::Battlefield, "Test Blue Finch");
    let mut s = Script::new(sc.build());
    s.activate(SCOUT).target_object(bird).pay().pass_all();
    s.cast("Test Fall").target_object(bird).pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass().cast("Test Drain").target_player(A).pass_all();
    assert!(!s.st.in_game(A));
    assert!(s.st.stack.is_empty());
}
#[test]
fn graveyard_watch_refuses_other_timing_owners_actions_or_counts() {
    for bad in [
        SHIELD.replace("+YouOwn", "+YouCtrl"),
        SHIELD.replace("Defined$ Remembered", "Defined$ Self"),
        SHIELD.replace("ValidTgts$ Creature", "ValidTgts$ Creature | TargetMax$ 2"),
        SHIELD.replace("Triggers$ Watch", "Triggers$ Watch | Duration$ Permanent"),
        SHIELD.replace("Destination$ Battlefield", "Destination$ Exile"),
        SHIELD.replace("Origin$ Battlefield", "Origin$ Hand"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
