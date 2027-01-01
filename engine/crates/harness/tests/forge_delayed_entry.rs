//! D-1263. An entry replacement made by a delayed trigger.
use card_model::{CounterKind::PlusOne, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, PlayerId, Primitive, Response, layers::chars, mana::ManaType::Green,
    testing::Scenario, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);

const FLASK: &str = "Name:Test Moss Flask\nManaCost:1\nTypes:Artifact\n\
 A:AB$ Mana | Cost$ T Sac<1/CARDNAME> | Produced$ G | TriggersWhenSpent$ Watch | SpellDescription$ Text.\n\
 SVar:Watch:Mode$ SpellCast | ValidCard$ Creature.Fox | ValidActivatingPlayer$ You | Execute$ Mark | TriggerDescription$ Text.\n\
 SVar:Mark:DB$ Effect | ReplacementEffects$ Later | RememberObjects$ TriggeredCard | ForgetOnMoved$ Stack\n\
 SVar:Later:Event$ Moved | Destination$ Battlefield | ValidCard$ Card.IsRemembered | ReplaceWith$ Grow | ReplacementResult$ Updated\n\
 SVar:Grow:DB$ PutCounter | ETB$ True | Defined$ ReplacedCard | CounterNum$ 1 | CounterType$ P1P1 | SubAbility$ Shelter\n\
 SVar:Shelter:DB$ Pump | Defined$ ReplacedCard | KW$ Hexproof | PumpZone$ Stack | Duration$ UntilYourNextTurn\nOracle:Text.";
const FOX: &str = "Name:Test Moss Fox\nManaCost:G\nTypes:Creature Fox\nPT:1/1\nOracle:";
const BEAR: &str = "Name:Test Moss Bear\nManaCost:G\nTypes:Creature Bear\nPT:2/2\nOracle:";
const ECHO: &str = "Name:Test Moss Echo\nManaCost:0\nTypes:Instant\n\
 A:SP$ CopySpellAbility | ValidTgts$ Creature.YouCtrl | TargetType$ Spell | SpellDescription$ Text.\nOracle:Copy target creature spell you control.";
const STOP: &str = "Name:Test Moss Stop\nManaCost:0\nTypes:Instant\n\
 A:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Counter target spell.";
const DOUBLE: &str = "Name:Test Moss Mirror\nManaCost:2\nTypes:Enchantment\n\
 R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ Twice | Description$ Text.\n\
 SVar:Twice:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ Total\nSVar:Total:ReplaceCount$CounterNum/Twice\nOracle:Text.";
fn scene(multi: bool) -> Script {
    let amount = if multi { 2 } else { 1 };
    let price = if multi { "G G" } else { "G" };
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                &FLASK.replace("Produced$ G", &format!("Produced$ G | Amount$ {amount}")),
                &FOX.replace("Cost:G", &format!("Cost:{price}")),
                BEAR,
                ECHO,
                STOP,
                DOUBLE,
            ],
            &[],
        ),
        1263,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.card(A, Battlefield, "Test Moss Flask");
    if multi {
        sc.card(A, Battlefield, "Test Moss Mirror");
    }
    sc.cards(
        A,
        Hand,
        &[
            "Test Moss Fox",
            "Test Moss Bear",
            "Test Moss Echo",
            "Test Moss Stop",
        ],
    );
    Script::new(sc.build())
}
#[test]
fn the_trigger_outlives_its_source_and_a_copy_gets_no_grant() {
    let mut s = scene(false);
    let flask = s.find(A, Battlefield, "Test Moss Flask").unwrap();
    let text = rules_text(s.st.card_def(flask)).join(" ");
    assert!(
        text.contains("Fox")
            && text.contains("additional +1/+1 counter")
            && text.contains("hexproof until your next turn"),
        "{text}"
    );
    s.tap("Test Moss Flask", Green).cast("Test Moss Fox");
    assert_eq!(s.st.stack.len(), 2);
    assert!(s.find(A, Graveyard, "Test Moss Flask").is_some());
    s.pass_all()
        .cast("Test Moss Echo")
        .target("Test Moss Fox")
        .pay()
        .pass_all()
        .pass_all();
    let copy = s.find(A, Battlefield, "Test Moss Fox").unwrap();
    assert_eq!(s.st.object(copy).counters_of(PlusOne), 0);
    assert!(!chars(&s.st, copy).has(Keyword::Hexproof));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut saved] {
        game.pass_all();
        let original = game
            .st
            .zones
            .battlefield
            .iter()
            .copied()
            .find(|&id| id != copy && game.name(id) == "Test Moss Fox")
            .unwrap();
        for (player, has) in [(A, true), (B, true), (A, false)] {
            for _ in 0..80 {
                if game.st.turn.active == player {
                    break;
                }
                assert_eq!(game.kind(), ChoiceKind::Priority);
                game.pass_all();
            }
            assert_eq!(game.st.turn.active, player);
            assert_eq!(game.st.object(original).counters_of(PlusOne), 1);
            assert_eq!(chars(&game.st, original).has(Keyword::Hexproof), has);
        }
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn two_units_trigger_separately_and_entry_counters_can_double() {
    // CR 616.1. Double after the first addition or after both.
    for (last, expected) in [(false, 3), (true, 4)] {
        let mut s = scene(true);
        s.tap("Test Moss Flask", Green).cast("Test Moss Fox");
        for _ in 0..16 {
            if s.kind() == ChoiceKind::Priority && s.st.stack.is_empty() {
                break;
            }
            if s.kind() == ChoiceKind::Priority {
                s.pass_all();
                continue;
            }
            s = Script::new(load_json(&save_json(&s.st)).unwrap());
            let response = match s.decision().prim {
                Primitive::Order => Response::Order((0..s.options().len()).collect()),
                Primitive::PickN { .. } => {
                    Response::Pick(vec![if last { s.options().len() - 1 } else { 0 }])
                }
                ref other => panic!("{other:?}"),
            };
            s.respond(response);
        }
        let id = s.find(A, Battlefield, "Test Moss Fox").unwrap();
        assert_eq!(s.st.object(id).counters_of(PlusOne), expected);
        assert!(chars(&s.st, id).has(Keyword::Hexproof));
    }
}

#[test]
fn absent_spell_and_different_subtype_receive_nothing() {
    let mut s = scene(false);
    s.tap("Test Moss Flask", Green).cast("Test Moss Bear");
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    let id = s.find(A, Battlefield, "Test Moss Bear").unwrap();
    assert!(!chars(&s.st, id).has(Keyword::Hexproof));
    assert_eq!(s.st.object(id).counters_of(PlusOne), 0);

    let mut s = scene(false);
    s.tap("Test Moss Flask", Green)
        .cast("Test Moss Fox")
        .cast("Test Moss Stop")
        .target("Test Moss Fox")
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.find(A, Graveyard, "Test Moss Fox").is_some());
    assert!(s.st.lasting.is_empty());
}

#[test]
fn reject_partial_entry_grants() {
    for bad in [
        FLASK.replace("UntilYourNextTurn", "Permanent"),
        FLASK.replace("Defined$ ReplacedCard", "Defined$ Self"),
        FLASK.replace("Card.IsRemembered", "Creature"),
        FLASK.replace("CounterNum$ 1", "CounterNum$ X"),
        FLASK.replace("CounterNum$ 1", "CounterNum$ 1 | Optional$ True"),
        FLASK.replace("PumpZone$ Stack", "PumpZone$ Hand"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}")
    }
}
// D-1264. The counter amount belongs to the resolved trigger.
const ROOST: &str = "Name:Test Mist Roost\nManaCost:2\nTypes:Enchantment\n\
 T:Mode$ SpellCast | ValidActivatingPlayer$ You | ValidCard$ Creature.Human | ActivatorThisTurnCast$ EQ1 | TriggerZones$ Battlefield | Execute$ Plan | TriggerDescription$ Text.\n\
 SVar:Plan:DB$ Effect | RememberObjects$ TriggeredCard | SetChosenNumber$ N | ReplacementEffects$ More | ExileOnMoved$ Stack\n\
 SVar:More:Event$ Moved | ValidCard$ Card.IsRemembered | Destination$ Battlefield | ReplacementResult$ Updated | ReplaceWith$ Give\n\
 SVar:Give:DB$ PutCounter | Defined$ ReplacedCard | ETB$ True | CounterType$ P1P1 | CounterNum$ Count$ChosenNumber\n\
 SVar:N:Count$Valid Bird.YouCtrl,Cat.YouCtrl\nOracle:Text.";
const PET: &str = "Name:Test Mist Pet\nManaCost:1\nTypes:Creature Cat Bird\nPT:1/1\nOracle:";
const ALL: &str = "Name:Test Mist Shape\nManaCost:1\nTypes:Creature Shapeshifter\nPT:1/1\nK:Changeling\nOracle:Changeling";
const GUEST: &str = "Name:Test Mist Guest\nManaCost:0\nTypes:Creature Human\nPT:1/1\nOracle:";
const LEAVE: &str = "Name:Test Mist Lift\nManaCost:0\nTypes:Instant\n\
 A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Return target creature to its owner's hand.";
fn counted(populated: bool) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                ROOST,
                PET,
                ALL,
                GUEST,
                &GUEST.replace("Guest", "Visitor"),
                &BEAR.replace("Cost:G", "Cost:0"),
                LEAVE,
                STOP,
            ],
            &[],
        ),
        1264,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.card(A, Battlefield, "Test Mist Roost");
    sc.card(B, Battlefield, "Test Mist Pet");
    if populated {
        sc.cards(A, Battlefield, &["Test Mist Pet", "Test Mist Shape"]);
    }
    sc.cards(
        A,
        Hand,
        &[
            "Test Mist Guest",
            "Test Mist Visitor",
            "Test Moss Bear",
            "Test Mist Lift",
            "Test Moss Stop",
        ],
    );
    Script::new(sc.build())
}
#[test]
fn first_matching_spell_takes_its_count_at_trigger_resolution() {
    for before in [true, false] {
        let mut s = counted(true);
        let roost = s.find(A, Battlefield, "Test Mist Roost").unwrap();
        let text = rules_text(s.st.card_def(roost)).join(" ");
        assert!(
            text.contains("first Human creature spell")
                && text.contains("Bird and/or Cat you control"),
            "{text}"
        );
        s.cast("Test Moss Bear")
            .pay()
            .pass_all()
            .cast("Test Mist Guest")
            .pay();
        assert_eq!(s.st.stack.len(), 2);
        if !before {
            s.pass_all();
        }
        s.cast("Test Mist Lift")
            .target("Test Mist Shape")
            .pay()
            .pass_all();
        if before {
            s.pass_all();
        }
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for game in [&mut s, &mut saved] {
            game.pass_all();
            let guest = game.find(A, Battlefield, "Test Mist Guest").unwrap();
            assert_eq!(
                game.st.object(guest).counters_of(PlusOne),
                if before { 1 } else { 2 }
            );
            game.cast("Test Mist Visitor").pay();
            assert_eq!(game.st.stack.len(), 1);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn the_first_cast_still_counts_if_countered_and_zero_adds_nothing() {
    for counter in [true, false] {
        let mut s = counted(false);
        s.cast("Test Mist Guest").pay();
        assert_eq!(s.st.stack.len(), 2);
        if counter {
            s.cast("Test Moss Stop")
                .target("Test Mist Guest")
                .pay()
                .pass_all()
                .pass_all();
            assert!(s.find(A, Graveyard, "Test Mist Guest").is_some());
        } else {
            s.pass_all().pass_all();
            let guest = s.find(A, Battlefield, "Test Mist Guest").unwrap();
            assert_eq!(s.st.object(guest).counters_of(PlusOne), 0);
        }
        s.cast("Test Mist Visitor").pay();
        assert_eq!(s.st.stack.len(), 1);
    }
}
#[test]
fn counted_entries_require_the_correct_count_and_duration() {
    for bad in [
        ROOST.replace("Cat.YouCtrl", "Cat.OppCtrl"),
        ROOST.replace("Bird.YouCtrl", "Bird"),
        ROOST.replace("Count$ChosenNumber", "Count$xPaid"),
        ROOST.replace("ExileOnMoved$ Stack", "ExileOnMoved$ Graveyard"),
        ROOST.replace("SetChosenNumber$ N", "SetChosenNumber$ N | Other$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2641. Cast a creature and fix its entry bonus on trigger resolution.
const TRAINER: &str = "Name:Test Moss Teacher\nManaCost:3\nTypes:Creature Wizard\nPT:1/2\n\
 T:Mode$ SpellCast | ValidCard$ Creature.cmcGE5 | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | Execute$ Teach | TriggerDescription$ Text.\n\
 SVar:Teach:DB$ Effect | RememberObjects$ TriggeredCard | ReplacementEffects$ Entry | ExileOnMoved$ Stack\n\
 SVar:Entry:Event$ Moved | ValidCard$ Card.IsRemembered | Destination$ Battlefield | ReplaceWith$ Add | ReplacementResult$ Updated\n\
 SVar:Add:DB$ PutCounter | Defined$ ReplacedCard | CounterType$ P1P1 | ETB$ True | CounterNum$ N\n\
 SVar:N:Remembered$CardManaCost/Minus.4\n\
 S:Mode$ Continuous | Affected$ Creature.YouCtrl+counters_GE3_P1P1 | AddKeyword$ Haste | Description$ Text.\nOracle:Text.";
const ELM: &str = "Name:Test Moss Elm\nManaCost:X X G\nTypes:Creature Treefolk\nPT:1/2\nA:AB$ GainLife | Cost$ T | LifeAmount$ 1 | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
const OAK: &str = "Name:Test Moss Oak\nManaCost:6\nTypes:Creature Treefolk\nPT:2/3\nOracle:";
const REMOVE: &str = "Name:Test Moss Cut\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const SPELL: &str = "Test Moss Elm";
const TEACHER: &str = "Test Moss Teacher";
fn value_scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[TRAINER, ELM, OAK, ECHO, STOP, DOUBLE, REMOVE], &[]),
        2641,
    );
    sc.turn(A, engine_core::turn::Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.card(A, Battlefield, TEACHER);
    sc.cards(A, Battlefield, &["Forest"; 8]);
    sc.cards(
        A,
        Hand,
        &[
            SPELL,
            "Test Moss Oak",
            "Test Moss Echo",
            "Test Moss Stop",
            "Test Moss Cut",
        ],
    );
    sc
}
#[test]
fn each_x_counts_on_the_stack_and_actual_counters_control_haste() {
    for x in [1, 2, 3] {
        let mut s = Script::new(value_scene().build());
        let text = rules_text(s.st.card_def(s.find(A, Battlefield, TEACHER).unwrap())).join(" ");
        assert!(
            text.contains("mana value 5 or greater") && text.contains("its mana value minus 4"),
            "{text}"
        );
        s.cast(SPELL).x(x).pay();
        assert_eq!(s.st.stack.len(), if x == 1 { 1 } else { 2 });
        if x > 1 {
            s.pass_all();
        }
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            let id = g.find(A, Battlefield, SPELL).unwrap();
            assert_eq!(
                g.st.object(id).counters_of(PlusOne),
                (2 * x + 1).saturating_sub(4)
            );
            assert_eq!(chars(&g.st, id).has(Keyword::Haste), x == 3);
            assert_eq!(g.has(|_,o|matches!(o,engine_core::OptionDesc::ActivateAbility{source,..} if *source==id)),x==3);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn a_copy_is_not_the_spell_and_the_source_may_leave_before_the_trigger_resolves() {
    let mut s = Script::new(value_scene().build());
    s.cast(SPELL)
        .x(3)
        .pay()
        .cast("Test Moss Cut")
        .target(TEACHER)
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.find(A, Graveyard, TEACHER).is_some());
    s.cast("Test Moss Echo")
        .target(SPELL)
        .pay()
        .pass_all()
        .pass_all();
    let copy = s.find(A, Battlefield, SPELL).unwrap();
    assert_eq!(s.st.object(copy).counters_of(PlusOne), 0);
    s.pass_all();
    let original =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .find(|&id| id != copy && s.name(id) == SPELL)
            .unwrap();
    assert_eq!(s.st.object(original).counters_of(PlusOne), 3);
    assert!(!chars(&s.st, original).has(Keyword::Haste));
}
#[test]
fn a_countered_spell_cannot_arm_a_later_entry_and_counters_can_double() {
    let mut sc = value_scene();
    sc.cards(A, Battlefield, &["Forest"; 3]);
    sc.card(A, Battlefield, "Test Moss Mirror");
    let mut s = Script::new(sc.build());
    s.cast(SPELL)
        .x(2)
        .pay()
        .cast("Test Moss Stop")
        .target(SPELL)
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.st.lasting.is_empty());
    s.cast("Test Moss Oak").pay().pass_all().pass_all();
    let oak = s.find(A, Battlefield, "Test Moss Oak").unwrap();
    assert_eq!(s.st.object(oak).counters_of(PlusOne), 4);
    assert!(chars(&s.st, oak).has(Keyword::Haste));
}
#[test]
fn reject_a_broken_spell_value_link() {
    for bad in [
        TRAINER.replace("Remembered$CardManaCost", "Count$CardManaCost"),
        TRAINER.replace("Creature.cmcGE5", "Creature.cmcGE3"),
        TRAINER.replace("ExileOnMoved$ Stack", "ForgetOnMoved$ Stack"),
        TRAINER.replace("Card.IsRemembered", "Card.Self"),
        TRAINER.replace(
            "ValidActivatingPlayer$ You",
            "ValidActivatingPlayer$ Opponent",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
