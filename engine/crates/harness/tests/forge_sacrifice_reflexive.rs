//! D-756. See docs/rules-notes/d756-sacrifice-reflexive.md.
use card_model::{CounterKind, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response, layers::chars, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const PRICE: &str = "Name:Test Vault Keeper\nManaCost:3\nTypes:Legendary Planeswalker Ajani\nLoyalty:3\n\
A:AB$ Sacrifice | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | Defined$ You | SacValid$ Vampire | Optional$ True | RememberSacrificed$ True | SubAbility$ After | SpellDescription$ Text.\n\
SVar:After:DB$ ImmediateTrigger | Execute$ Hit | ConditionDefined$ RememberedLKI | ConditionPresent$ Card | ConditionCompare$ GE1 | SubAbility$ Done\nSVar:Done:DB$ Cleanup | ClearRemembered$ True\n\
SVar:Hit:DB$ DealDamage | ValidTgts$ Any | NumDmg$ 3 | SubAbility$ Life\nSVar:Life:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";
const FLY: &str = "Name:Test Vault Pilot\nManaCost:3\nTypes:Legendary Planeswalker Ajani\nLoyalty:3\n\
A:AB$ Sacrifice | Cost$ SubCounter<2/LOYALTY> | Planeswalker$ True | SacValid$ Creature | RememberSacrificed$ True | SubAbility$ After | SpellDescription$ Text.\n\
SVar:After:DB$ ImmediateTrigger | Execute$ Hit | ConditionDefined$ RememberedLKI | ConditionPresent$ Creature | RememberObjects$ RememberedLKI | SubAbility$ Done\n\
SVar:Hit:DB$ DealDamage | ValidTgts$ Any | NumDmg$ X | SubAbility$ Cards\n\
SVar:Cards:DB$ Draw | ConditionDefined$ DelayTriggerRememberedLKI | ConditionPresent$ Bird | NumCards$ X\n\
SVar:Done:DB$ Cleanup | ClearRemembered$ True\nSVar:X:TriggerRemembered$CardPower\nOracle:Text.";
const CALL: &str = "Name:Test Vault Guard\nManaCost:3\nTypes:Creature Bird\nPT:1/1\n\
T:Mode$ AttackersDeclared | AttackingPlayer$ You | Execute$ Pay | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
SVar:Pay:DB$ Sacrifice | Defined$ You | Amount$ X | SacValid$ Treasure | Optional$ True | RememberSacrificed$ True | SubAbility$ After\n\
SVar:After:DB$ ImmediateTrigger | Execute$ Fly | ConditionDefined$ RememberedLKI | ConditionPresent$ Card | RememberObjects$ RememberedLKI | SubAbility$ Done\n\
SVar:Fly:DB$ Pump | ValidTgts$ Creature | KW$ Double Strike | TargetMin$ 0 | TargetMax$ N | TgtPrompt$ Select creatures.\n\
SVar:Done:DB$ Cleanup | ClearRemembered$ True\nSVar:N:TriggerRemembered$Amount\nSVar:X:Count$Valid Treasure.YouCtrl\nOracle:Text.";
const VEIL: &str = "Name:Test Vault Veil\nManaCost:1\nTypes:Kindred Enchantment Vampire\nOracle:";
const FOX: &str = "Name:Test Vault Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/1\nOracle:";
const GEM: &str = "Name:Test Vault Gem\nManaCost:1\nTypes:Artifact Treasure\nOracle:";
const KILL: &str = "Name:Test Vault Bolt\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Destroy target creature.";
fn setup(text: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[text, VEIL, FOX, GEM, KILL], &[]),
        756,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc
}
#[test]
fn sacrificing_a_noncreature_can_trigger_and_declining_cannot() {
    for pay in [false, true] {
        let mut sc = setup(PRICE);
        let source = sc.card(A, Battlefield, "Test Vault Keeper");
        sc.counters(source, CounterKind::LOYALTY, 3);
        sc.card(A, Battlefield, "Test Vault Veil");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(source)).join(" ");
        assert!(
            text.contains("When you do") && text.contains("any target"),
            "{text}"
        );
        s.activate("Test Vault Keeper").pass_all();
        assert_eq!(s.kind(), ChoiceKind::Sacrifice);
        if pay {
            s.respond(Response::Pick(vec![0])).target_player(B);
            assert_eq!(s.st.stack.len(), 1);
            s.pass_all();
            assert_eq!(s.st.player(A).life, 42);
            assert_eq!(s.st.player(B).life, 37);
        } else {
            s.respond(Response::Pick(vec![]));
            assert!(s.st.stack.is_empty());
            assert_eq!(s.st.player(A).life, 40);
        }
    }
}
#[test]
fn power_and_subtype_are_fixed_before_the_trigger_chooses_its_target() {
    for bird in [false, true] {
        let text = FLY.replace(
            "ConditionPresent$ Bird",
            if bird {
                "ConditionPresent$ Fox"
            } else {
                "ConditionPresent$ Bird"
            },
        );
        let mut sc = setup(&text);
        let source = sc.card(A, Battlefield, "Test Vault Pilot");
        sc.counters(source, CounterKind::LOYALTY, 3);
        let fox = sc.card(A, Battlefield, "Test Vault Fox");
        sc.counters(fox, CounterKind::PlusOne, 3);
        let mut s = Script::new(sc.build());
        s.activate("Test Vault Pilot").pass_all();
        if s.kind() == ChoiceKind::Sacrifice {
            s.respond(Response::Pick(vec![0]));
        }
        assert!(!s.st.still_there(fox));
        let mark = s.events.len();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.target_player(B).pass_all();
            assert_eq!(g.st.player(B).life, 36);
            assert_eq!(g.st.zones.list(Hand, A).len(), if bird { 4 } else { 0 });
        }
        assert_eq!(&s.events[mark..], saved.events);
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
        assert_eq!(player_view(&s.st, B), player_view(&saved.st, B));
    }
}
#[test]
fn if_the_only_target_leaves_the_draw_also_fails() {
    let text = FLY.replace("ConditionPresent$ Bird", "ConditionPresent$ Fox");
    let mut sc = setup(&text);
    let source = sc.card(A, Battlefield, "Test Vault Pilot");
    sc.counters(source, CounterKind::LOYALTY, 3);
    sc.card(A, Battlefield, "Test Vault Fox");
    sc.card(A, Hand, "Test Vault Bolt");
    let victim = sc.card(B, Battlefield, "Test Vault Fox");
    let mut s = Script::new(sc.build());
    s.activate("Test Vault Pilot").pass_all();
    if s.kind() == ChoiceKind::Sacrifice {
        s.respond(Response::Pick(vec![0]));
    }
    s.target_object(victim);
    s.cast("Test Vault Bolt")
        .target_object(victim)
        .pass_all()
        .pass_all();
    assert!(s.st.zones.list(Hand, A).is_empty());
}
#[test]
fn one_reflexive_trigger_offers_up_to_the_number_actually_sacrificed() {
    for n in 0..=2 {
        let mut sc = setup(CALL);
        sc.turn(A, Step::BeginningOfCombat);
        let guard = sc.card(A, Battlefield, "Test Vault Guard");
        sc.cards(
            A,
            Battlefield,
            &[
                "Test Vault Gem",
                "Test Vault Gem",
                "Test Vault Gem",
                "Test Vault Fox",
                "Test Vault Fox",
            ],
        );
        let mut s = Script::new(sc.build());
        s.pass_all().pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker: guard,
                defender: B,
            }
        });
        while s.kind() == ChoiceKind::DeclareAttackers {
            s.respond(Response::Pick(vec![]));
        }
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::Sacrifice);
        s.respond(Response::Pick((0..n).collect()))
            .keep_graveyard_order();
        if n == 0 {
            assert!(s.st.stack.is_empty());
            continue;
        }
        assert_eq!(s.kind(), ChoiceKind::ChooseTargets { slot: 0 });
        assert!(matches!(s.next.as_ref().unwrap().prim,Primitive::PickN{min:0,max} if max==n));
        s.respond(Response::Pick((0..n).collect()));
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert_eq!(
            s.st.zones
                .battlefield
                .iter()
                .filter(|id| chars(&s.st, **id).keywords.contains(&Keyword::DoubleStrike))
                .count(),
            n
        );
    }
}
#[test]
fn reject_an_unproven_lki_condition_or_an_unrelated_target_count() {
    let price = PRICE.replace("Vampire", "Artifact");
    let fly = FLY.replace("Bird", "Ajani");
    let call = CALL.replace("Treasure", "Artifact");
    for text in [&price, &fly, &call] {
        assert!(
            forge_test_blockers(text).is_empty(),
            "{:?}",
            forge_test_blockers(text)
        );
    }
    for text in [
        price.replace("ConditionPresent$ Card", "ConditionPresent$ Creature"),
        fly.replace(
            "TriggerRemembered$CardPower",
            "TriggerRemembered$CardToughness",
        ),
        call.replace("Count$Valid Artifact.YouCtrl", "Count$Valid Artifact"),
        call.replace("TriggerRemembered$Amount", "Count$Valid Creature"),
        call.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&text).is_empty(), "{text}");
    }
}

#[test]
fn a_sacrificed_token_counts_even_after_it_ceases_to_exist() {
    let nest = "Name:Test Vault Nest\nManaCost:0\nTypes:Sorcery\nA:SP$ Token | TokenScript$ test_bird | SpellDescription$ Text.\nOracle:Text.";
    let bird =
        "Name:Test Vault Lark\nManaCost:no cost\nTypes:Creature Bird\nColors:blue\nPT:2/2\nOracle:";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[FLY, nest], &[("test_bird", bird)]),
        756,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    let source = sc.card(A, Battlefield, "Test Vault Pilot");
    sc.counters(source, CounterKind::LOYALTY, 3);
    sc.card(A, Hand, "Test Vault Nest");
    let mut s = Script::new(sc.build());
    s.cast("Test Vault Nest").pass_all();
    let token =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .find(|id| s.st.object(*id).is_token)
            .unwrap();
    s.activate("Test Vault Pilot").pass_all();
    if s.kind() == ChoiceKind::Sacrifice {
        s.respond(Response::Pick(vec![0]));
    }
    assert!(!s.st.still_there(token));
    assert!(
        s.st.zones
            .list(Graveyard, A)
            .iter()
            .all(|id| !s.st.object(*id).is_token)
    );
    s.target_player(B).pass_all();
    assert_eq!(s.st.player(B).life, 38);
    assert_eq!(s.st.zones.list(Hand, A).len(), 2);
}

// D-1297. A sacrifice price in the trigger's execution record.
const PYRE:&str="Name:Test Night Pyre
ManaCost:3
Types:Creature Elemental
PT:2/3
T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | Execute$ Pay | TriggerZones$ Battlefield | TriggerDescription$ Text.
SVar:Pay:AB$ ImmediateTrigger | Cost$ Sac<1/Creature.StrictlyOther/another creature> | Execute$ Burn | AILogic$ SacForDamage | RememberObjects$ Sacrificed | TriggerDescription$ Text.
SVar:Burn:DB$ DealDamage | ValidTgts$ Any | NumDmg$ Power | SubAbility$ Make
SVar:Make:DB$ Token | TokenAmount$ 2 | TokenScript$ r_1_1_test_spark
SVar:Power:TriggerRemembered$CardPower
Oracle:At the beginning of your end step, you may sacrifice another creature. When you do, this creature deals damage equal to that creature's power to any target and you create two tokens.";
const SPARK: (&str, &str) = (
    "r_1_1_test_spark",
    "Name:Test Spark\nManaCost:no cost\nColors:red\nTypes:Creature Elemental\nPT:1/1\nOracle:",
);
const PYRE_NAME: &str = "Test Night Pyre";
fn pyre(text: &str) -> Scenario {
    let make = "Name:Test Flint\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenScript$ r_1_1_test_spark | SpellDescription$ Text.\nOracle:Text.";
    let weak = "Name:Test Puddle\nManaCost:0\nTypes:Creature Ooze\nPT:-2/3\nOracle:";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[text, make, weak, FOX, KILL], &[SPARK]),
        1297,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Battlefield, PYRE_NAME);
    sc
}
fn sparks(s: &Script) -> usize {
    s.st.zones
        .battlefield
        .iter()
        .filter(|&&x| s.st.object(x).is_token)
        .count()
}
#[test]
fn power_is_last_known_and_the_second_trigger_needs_a_legal_target() {
    for illegal in [false, true] {
        let mut sc = pyre(PYRE);
        let fox = sc.card(A, Battlefield, "Test Vault Fox");
        sc.counters(fox, CounterKind::PlusOne, 3);
        let victim = sc.card(B, Battlefield, "Test Vault Fox");
        sc.card(A, Hand, "Test Vault Bolt");
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(s.find(A, Battlefield, PYRE_NAME).unwrap())).join(" ");
        assert!(
            words.contains("may sacrifice another creature")
                && words.contains("When you do")
                && words.contains("damage equal to that creature's power to any target"),
            "{words}"
        );
        s.pass_all();
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::Sacrifice);
        assert_eq!(s.options(), [OptionDesc::Card { card: fox }]);
        s.respond(Response::Pick(vec![0]));
        assert!(!s.st.still_there(fox));
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            if illegal {
                g.target_object(victim)
                    .cast("Test Vault Bolt")
                    .target_object(victim)
                    .pass_all()
                    .pass_all();
                assert_eq!(sparks(g), 0);
            } else {
                g.target_player(B);
                assert_eq!(g.st.stack.len(), 1);
                assert_eq!(sparks(g), 0);
                g.pass_all();
                assert_eq!(g.st.player(B).life, 36);
                assert_eq!(sparks(g), 2);
            }
            g.st.check_invariants().unwrap();
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn a_token_still_supplies_power_and_zero_damage_still_creates_tokens() {
    for token in [false, true] {
        let mut sc = pyre(PYRE);
        if token {
            sc.card(A, Hand, "Test Flint");
        } else {
            sc.card(A, Battlefield, "Test Puddle");
        }
        let mut s = Script::new(sc.build());
        if token {
            s.cast("Test Flint").pay().pass_all();
        }
        s.pass_all()
            .pass_all()
            .respond(Response::Pick(vec![0]))
            .target_player(B)
            .pass_all();
        assert_eq!(s.st.player(B).life, if token { 39 } else { 40 });
        assert_eq!(sparks(&s), 2);
    }
}
#[test]
fn no_available_creature_or_an_empty_choice_creates_no_damage_trigger() {
    for present in [false, true] {
        let mut sc = pyre(PYRE);
        if present {
            sc.card(A, Battlefield, "Test Vault Fox");
        }
        let mut s = Script::new(sc.build());
        s.pass_all().pass_all();
        if present {
            s.respond(Response::Pick(vec![]));
        }
        assert!(s.st.stack.is_empty());
        assert_eq!(sparks(&s), 0);
        assert_eq!(s.st.zones.battlefield.len(), if present { 2 } else { 1 });
    }
}
#[test]
fn the_source_can_leave_while_the_parent_is_on_the_stack() {
    let text = PYRE
        .replace("Creature.StrictlyOther", "Creature.Other")
        .replace(" | RememberObjects$ Sacrificed", "")
        .replace(
            "TriggerRemembered$CardPower",
            "Spawner>Sacrificed$CardPower",
        )
        .replace(" | SubAbility$ Make", "")
        .replace(
            "SVar:Make:DB$ Token | TokenAmount$ 2 | TokenScript$ r_1_1_test_spark\n",
            "",
        )
        .replace(" and you create two tokens", "");
    let mut sc = pyre(&text);
    sc.card(A, Battlefield, "Test Vault Fox");
    sc.card(A, Hand, "Test Vault Bolt");
    let mut s = Script::new(sc.build());
    let source = s.find(A, Battlefield, PYRE_NAME).unwrap();
    s.pass_all()
        .cast("Test Vault Bolt")
        .target_object(source)
        .pass_all()
        .pass_all();
    s.respond(Response::Pick(vec![0]))
        .target_player(B)
        .pass_all();
    assert_eq!(s.st.player(B).life, 39);
    assert_eq!(sparks(&s), 0);
    assert!(s.st.zones.battlefield.is_empty());
}
#[test]
fn reject_mismatched_power_sources_or_extra_costs() {
    for bad in [
        PYRE.replace("Sac<1/", "Sac<2/"),
        PYRE.replace("RememberObjects$ Sacrificed", "RememberObjects$ Targeted"),
        PYRE.replace("TokenAmount$ 2", "TokenAmount$ X"),
        PYRE.replace("ValidTgts$ Any", "ValidTgts$ Opponent"),
        PYRE.replace("TokenAmount$ 2", "TokenAmount$ 2 | TokenTapped$ True"),
        PYRE.replace(
            "TriggerRemembered$CardPower",
            "TriggerRemembered$CardToughness",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2635. The amount is known before responses, the affected set
// is determined later, and the original spell needs no targets.
const STORM: &str = "Name:Test Vault Storm\nManaCost:0\nTypes:Sorcery\n\
A:SP$ Sacrifice | SacValid$ Creature | RememberSacrificed$ True | SubAbility$ When | SpellDescription$ Text.\n\
SVar:When:DB$ ImmediateTrigger | Execute$ Shrink | ConditionDefined$ RememberedLKI | ConditionPresent$ Creature | RememberObjects$ RememberedLKI | SubAbility$ Clear\n\
SVar:Shrink:DB$ PumpAll | ValidCards$ Creature | NumAtt$ -N | NumDef$ -N\n\
SVar:N:TriggerRemembered$CardToughness\nSVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const RAIN: &str = "Test Vault Storm";
const FLASH: &str =
    "Name:Test Vault Bear\nManaCost:0\nTypes:Creature Bear\nPT:4/6\nK:Flash\nOracle:Flash";
const WEAK: &str = "Name:Test Vault Tortoise\nManaCost:0\nTypes:Creature Turtle\nPT:0/2\nOracle:";
const BEAR: &str = "Test Vault Bear";
fn storm() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[STORM, FLASH, WEAK, KILL, FOX], &[]),
        2635,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Hand, RAIN);
    sc
}
#[test]
fn cr_603_12_the_sacrifice_defines_x_before_players_respond() {
    let mut sc = storm();
    let food = sc.card(A, Battlefield, "Test Vault Tortoise");
    sc.counters(food, CounterKind::PlusOne, 2);
    let own = sc.card(A, Battlefield, BEAR);
    let theirs = sc.card(B, Battlefield, BEAR);
    sc.cards(B, Hand, &[BEAR, BEAR]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, RAIN).unwrap())).join(" ");
    assert!(
        text.contains("When you do")
            && text.contains("-X/-X until end of turn")
            && text.contains("sacrificed creature's toughness"),
        "{text}"
    );
    s.cast(RAIN);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::Sacrifice);
    assert!(matches!(
        s.decision().prim,
        Primitive::PickN { min: 1, max: 1 }
    ));
    s.pick("sacrifice", |_, o| *o == OptionDesc::Card { card: food });
    assert!(s.find(A, Graveyard, RAIN).is_some());
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.stack[0].facts.amount, 4);
    for p in [A, B] {
        assert_eq!(player_view(&s.st, p).stack[0].x, 4);
    }
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut saved] {
        game.pass().cast(BEAR).pay().pass_all();
        let early = *game.st.zones.battlefield.last().unwrap();
        game.pass_all();
        for id in [own, theirs, early] {
            let stats = chars(&game.st, id);
            assert_eq!((stats.power, stats.toughness), (Some(0), Some(2)));
        }
        game.pass().cast(BEAR).pay().pass_all();
        let late = *game.st.zones.battlefield.last().unwrap();
        assert_eq!(chars(&game.st, late).toughness, Some(6));
        for _ in 0..4 {
            if game.st.turn.active == B {
                break;
            }
            game.pass_all();
        }
        assert_eq!(game.st.turn.active, B);
        for id in [own, theirs, early, late] {
            assert_eq!(chars(&game.st, id).toughness, Some(6));
        }
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn the_spell_can_be_cast_without_a_creature_but_requires_a_sacrifice_to_trigger() {
    for during in [false, true] {
        let mut sc = storm();
        sc.card(A, Hand, BEAR);
        let victim = sc.card(B, Battlefield, "Test Vault Fox");
        let mut s = Script::new(sc.build());
        s.cast(RAIN);
        if during {
            s.cast(BEAR).pay().pass_all();
        }
        s.pass_all();
        if s.kind() == ChoiceKind::Sacrifice {
            s.respond(Response::Pick(vec![0]));
        }
        assert_eq!(s.st.stack.len(), usize::from(during));
        if during {
            assert!(s.find(A, Graveyard, BEAR).is_some());
            s.pass_all();
        }
        assert_eq!(s.st.still_there(victim), !during);
    }
}
#[test]
fn mismatched_penalties_and_different_measurements_are_blocked() {
    for bad in [
        STORM.replace("NumAtt$ -N", "NumAtt$ +N"),
        STORM.replace("NumDef$ -N", "NumDef$ -2"),
        STORM.replace("CardToughness", "CardPower"),
        STORM.replace("ValidCards$ Creature", "ValidCards$ Creature.OppCtrl"),
        STORM.replace("RememberObjects$ RememberedLKI", "RememberObjects$ Self"),
        STORM.replace("SacValid$ Creature", "SacValid$ Creature | Optional$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
