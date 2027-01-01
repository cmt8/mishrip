//! D-219. See docs/rules-notes/d219-incubate.md.
use card_model::{CardType, CounterKind};
use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{Event, GameConfig, ObjectId, PlayerId, Response, step};
use harness::script::Script;
use harness::{forge_test_catalog, load_json, save_json};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const TOKENS: [(&str, &str); 2] = [
    (
        "incubator_c_0_0_a_phyrexian",
        "Name:Test Capsule\nManaCost:no cost\nTypes:Artifact Incubator\n\
        A:AB$ SetState | Cost$ 2 | Mode$ Transform | SpellDescription$ Transform this token.\n\
        AlternateMode:DoubleFaced\nOracle:Text.\n\nALTERNATE\n\n\
        Name:Test Emergence\nManaCost:no cost\nTypes:Artifact Creature Phyrexian\nPT:0/0\nOracle:",
    ),
    (
        "test_bear",
        "Name:Test Cub\nManaCost:no cost\nTypes:Creature Bear\nPT:2/2\nOracle:",
    ),
];

const INC: &str = "Name:Test Hatch\nManaCost:0\nTypes:Sorcery\n\
    A:SP$ Incubate | Amount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Twin\nManaCost:0\nTypes:Instant\n\
    A:SP$ CopyPermanent | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const BEAR: &str = "Name:Test Bear\nManaCost:1 G\nTypes:Creature Bear\nPT:2/2\nOracle:";
const PLUS: &str = "Name:Test Multiply\nManaCost:0\nTypes:Enchantment\n\
    R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ More | Description$ Text.\n\
    SVar:More:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ X\n\
    SVar:X:ReplaceCount$CounterNum/Twice\nOracle:Text.";
const TWICE: &str = "Name:Test Duplicate\nManaCost:0\nTypes:Enchantment\n\
    R:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | ReplaceWith$ More | Description$ Text.\n\
    SVar:More:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";

fn scene(spell: &str, extra: &[&str]) -> Scenario {
    let mut cards = vec![spell, BEAR, COPY];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&cards, &TOKENS),
        219,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.cards(A, Zone::Battlefield, &["Island"; 6]);
    sc.card(A, Zone::Hand, "Test Hatch");
    sc
}

fn tokens(s: &Script) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.st.object(id).is_token)
        .collect()
}

#[test]
fn transform_preserves_the_same_object_and_its_counters_through_replay() {
    let mut s = Script::new(scene(INC, &[]).build());
    s.cast("Test Hatch").pass_all();
    let id = tokens(&s)[0];
    let c = chars(&s.st, id);
    assert!(c.is(CardType::Artifact) && c.has_subtype("Incubator"));
    assert!(!c.is(CardType::Creature));
    assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 3);
    s.activate("Test Capsule").pay().pass();
    let mut loaded = load_json(&save_json(&s.st)).unwrap();
    let pass = s
        .options()
        .iter()
        .position(|o| matches!(o, engine_core::OptionDesc::Pass))
        .unwrap();
    step(&mut loaded, Response::Pick(vec![pass])).unwrap();
    s.pass();
    assert_eq!(s.st.state_hash(), loaded.state_hash());
    let c = chars(&s.st, id);
    assert!(c.is(CardType::Artifact) && c.is(CardType::Creature) && c.has_subtype("Phyrexian"));
    assert_eq!((c.power, c.toughness), (Some(3), Some(3)));
    assert_eq!(s.count(|e| matches!(e, Event::TokenCreated { .. })), 1);
    assert_eq!(s.count(|e| matches!(e, Event::Transformed { .. })), 1);
}

#[test]
fn one_replacement_doubles_the_tokens_and_another_doubles_each_entrys_counters() {
    let mut sc = scene(INC, &[TWICE, PLUS]);
    sc.cards(A, Zone::Battlefield, &["Test Duplicate", "Test Multiply"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Hatch").pass_all();
    assert_eq!(tokens(&s).len(), 2);
    for token in tokens(&s) {
        assert_eq!(s.st.object(token).counters_of(CounterKind::PlusOne), 6);
    }
}

#[test]
fn added_and_substituted_tokens_receive_the_entry_counters() {
    for (kind, expected) in [("AddToken | Amount$ 1", 2), ("ReplaceToken", 1)] {
        let change = TWICE.replace(
            "Type$ Amount",
            &format!("Type$ {kind} | TokenScript$ test_bear"),
        );
        let mut sc = scene(INC, &[&change]);
        sc.card(A, Zone::Battlefield, "Test Duplicate");
        let mut s = Script::new(sc.build());
        s.cast("Test Hatch").pass_all();
        assert_eq!(tokens(&s).len(), expected);
        let bear = s.find(A, Zone::Battlefield, "Test Cub").unwrap();
        assert_eq!(s.st.object(bear).counters_of(CounterKind::PlusOne), 3);
        assert_eq!(chars(&s.st, bear).power, Some(5));
    }
}

#[test]
fn twice_uses_two_creation_events_with_the_same_resolved_amount() {
    let spell = INC.replace("Amount$ 3", "Amount$ Count$Valid Land.YouCtrl | Times$ 2");
    let change = TWICE.replace(
        "Type$ Amount",
        "Type$ AddToken | Amount$ 1 | TokenScript$ test_bear",
    );
    let mut sc = scene(&spell, &[&change]);
    sc.card(A, Zone::Battlefield, "Test Duplicate");
    let mut s = Script::new(sc.build());
    s.cast("Test Hatch").pass_all();
    assert_eq!(tokens(&s).len(), 4);
    for token in tokens(&s) {
        assert_eq!(s.st.object(token).counters_of(CounterKind::PlusOne), 6);
    }
}

#[test]
fn a_departed_target_supplies_its_controller_and_mana_value() {
    let spell = "Name:Test Hatch\nManaCost:0\nTypes:Sorcery\n\
        A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Exile | ValidTgts$ Creature | SubAbility$ Hatch | SpellDescription$ Text.\n\
        SVar:Hatch:DB$ Incubate | Defined$ TargetedController | Amount$ X\nSVar:X:Targeted$CardManaCost\nOracle:Text.";
    let mut sc = scene(spell, &[]);
    let bear = sc.card(B, Zone::Battlefield, "Test Bear");
    let mut s = Script::new(sc.build());
    s.cast("Test Hatch").target_object(bear).pass_all();
    let id = tokens(&s)[0];
    assert_eq!(s.st.object(id).owner, B);
    assert_eq!(chars(&s.st, id).controller, B);
    assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 2);
}

#[test]
fn the_copy_has_both_faces_but_does_not_copy_the_counters() {
    let mut sc = scene(INC, &[]);
    sc.card(A, Zone::Hand, "Test Twin");
    let mut s = Script::new(sc.build());
    s.cast("Test Hatch").pass_all();
    let original = tokens(&s)[0];
    s.cast("Test Twin").target_object(original).pass_all();
    let copy = tokens(&s)[1];
    assert!(s.st.object(copy).copy.as_ref().unwrap().faces);
    assert_eq!(s.st.object(copy).counters_of(CounterKind::PlusOne), 0);
}

#[test]
fn zero_incubates_a_real_token_which_dies_when_transformed() {
    let spell = INC.replace("Amount$ 3", "Amount$ 0");
    let mut s = Script::new(scene(&spell, &[]).build());
    s.cast("Test Hatch").pass_all();
    assert_eq!(tokens(&s).len(), 1);
    s.activate("Test Capsule").pay().pass_all();
    assert!(tokens(&s).is_empty());
}

#[test]
fn reject_malformed_or_unsupported_incubation() {
    for invalid in [
        "",
        "Amount$ Undefined",
        "Amount$ 3 | Times$ X",
        "Amount$ 2 | Times$ 0",
        "Amount$ 4 | Defined$ TriggeredActivator",
        "Amount$ 2 | TokenAttacking$ True",
    ] {
        let tokens = TOKENS.map(|(k, s)| (k.to_string(), s.to_string()));
        let lib = card_db::forge::Library::build(
            &[("invalid".into(), INC.replace("Amount$ 3", invalid))],
            &tokens,
            None,
        );
        assert!(!lib.blocked.is_empty(), "{invalid}");
    }
}

#[test]
fn a_cast_trigger_uses_the_mana_value_of_the_spell_on_the_stack() {
    let maker = "Name:Test Cultivator\nManaCost:0\nTypes:Enchantment\n\
        T:Mode$ SpellCast | ValidCard$ Sorcery | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | Execute$ Hatch | TriggerDescription$ Text.\n\
        SVar:Hatch:DB$ Incubate | Amount$ TriggeredSpellAbility$CardManaCostLKI\nOracle:Text.";
    let spell = "Name:Test Hatch\nManaCost:X U\nTypes:Sorcery\n\
        A:SP$ Draw | NumCards$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
    let mut sc = scene(spell, &[maker]);
    sc.card(A, Zone::Battlefield, "Test Cultivator");
    let mut s = Script::new(sc.build());
    s.cast("Test Hatch").x(3).pay().pass_all();
    let token = tokens(&s)[0];
    assert_eq!(s.st.object(token).counters_of(CounterKind::PlusOne), 4);
    assert_eq!(s.st.stack.len(), 1);
}

// D-226. Choosing a permanent on resolution, targeting one, and transforming a group.
const CHOOSE: &str = "Name:Test Hatch\nManaCost:0\nTypes:Sorcery\n\
    A:SP$ Incubate | Amount$ 2 | SubAbility$ Select | SpellDescription$ Text.\n\
    SVar:Select:DB$ SetState | Choices$ Incubator.token+YouCtrl | ChoiceTitle$ Text | Mandatory$ True | Mode$ Transform\nOracle:Text.";
const ALL: &str = "Name:Test Hatch\nManaCost:0\nTypes:Sorcery\n\
    A:SP$ SetState | Defined$ Valid Incubator.token+YouCtrl | Mode$ Transform | SpellDescription$ Text.\nOracle:Text.";
const MAKE: &str = "Name:Test Nest Box\nManaCost:0\nTypes:Instant\n\
    A:SP$ Incubate | Amount$ 5 | SpellDescription$ Text.\nOracle:Text.";
const TARGET: &str = "Name:Test Turn\nManaCost:0\nTypes:Instant\n\
    A:SP$ SetState | ValidTgts$ Incubator.token+YouCtrl | Mode$ Transform | SpellDescription$ Text.\nOracle:Transform target Incubator token you control.";

#[test]
fn choose_between_an_older_incubator_and_the_new_one() {
    use engine_core::{Agent, ChoiceKind, OptionDesc, player_view};
    let mut sc = scene(CHOOSE, &[MAKE]);
    sc.card(A, Zone::Hand, "Test Nest Box");
    let mut s = Script::new(sc.build());
    s.cast("Test Nest Box").pass_all();
    let old = tokens(&s)[0];
    s.cast("Test Hatch").pass_all();
    let fresh = tokens(&s)[1];
    assert_eq!(s.kind(), ChoiceKind::TransformChoice);
    assert_eq!(
        s.options(),
        &[
            OptionDesc::Card { card: old },
            OptionDesc::Card { card: fresh }
        ]
    );
    let view = player_view(&s.st, A);
    let mut agent = ai::HeuristicAgent::new(1, s.st.catalog.clone());
    assert_eq!(agent.decide(&view, s.decision()), Response::Pick(vec![0]));
    let mut random = ai::RandomAgent::new(1);
    s.decision()
        .validate(&random.decide(&view, s.decision()))
        .unwrap();
    let before = s.st.state_hash();
    for bad in [vec![], vec![2], vec![0, 1]] {
        assert!(step(&mut s.st, Response::Pick(bad)).is_err());
        assert_eq!(s.st.state_hash(), before);
    }
    let mut loaded = load_json(&save_json(&s.st)).unwrap();
    let answer = Response::Pick(vec![1]);
    step(&mut loaded, answer.clone()).unwrap();
    s.respond(answer);
    assert_eq!(loaded.state_hash(), s.st.state_hash());
    assert_eq!(chars(&s.st, fresh).power, Some(2));
    assert!(chars(&s.st, old).has_subtype("Incubator"));
}

#[test]
fn transform_every_matching_token_but_leave_the_opponents_alone() {
    let mut sc = scene(ALL, &[MAKE]);
    sc.cards(A, Zone::Hand, &["Test Nest Box"; 2]);
    sc.card(B, Zone::Hand, "Test Nest Box");
    let mut s = Script::new(sc.build());
    s.cast("Test Nest Box").pass_all();
    s.cast("Test Nest Box").pass_all();
    s.pass().cast("Test Nest Box").pass_all();
    s.cast("Test Hatch").pass_all();
    assert_eq!(tokens(&s).len(), 3);
    assert_eq!(s.count(|e| matches!(e, Event::Transformed { .. })), 2);
    for id in tokens(&s) {
        assert_eq!(
            chars(&s.st, id).power,
            if s.st.object(id).owner == A {
                Some(5)
            } else {
                None
            }
        );
    }
}

#[test]
fn recheck_a_target_when_it_has_already_transformed() {
    let mut sc = scene(INC, &[TARGET]);
    sc.cards(A, Zone::Hand, &["Test Turn"; 2]);
    let mut s = Script::new(sc.build());
    s.cast("Test Hatch").pass_all();
    let id = tokens(&s)[0];
    s.cast("Test Turn").target_object(id);
    s.cast("Test Turn").target_object(id).pass_all().pass_all();
    assert_eq!(chars(&s.st, id).power, Some(3));
    assert_eq!(s.count(|e| matches!(e, Event::Transformed { .. })), 1);
}

#[test]
fn do_not_guess_a_transform_group_or_an_optional_choice() {
    for invalid in [
        CHOOSE.replace("Mandatory$ True", "Mandatory$ False"),
        CHOOSE.replace("ChoiceTitle$ Text", "Amount$ 2"),
        TARGET.replace("Incubator.token+YouCtrl", "Player"),
        TARGET.replace("Mode$ Transform", "Defined$ Self | Mode$ Transform"),
        ALL.replace("Valid Incubator.token+YouCtrl", "Valid Card.Unsupported"),
    ] {
        let tokens = TOKENS.map(|(k, s)| (k.to_string(), s.to_string()));
        let lib =
            card_db::forge::Library::build(&[("invalid".into(), invalid.clone())], &tokens, None);
        assert!(!lib.blocked.is_empty(), "{invalid}");
    }
}

// D-1123. Count permanents that actually changed zones.
const EXILE_THEN_HATCH: &str = "Name:Test Hatch\nManaCost:0\nTypes:Instant\n\
 A:SP$ ChangeZoneAll | Origin$ Battlefield | Destination$ Exile | ChangeType$ Creature | RememberChanged$ True | SubAbility$ Next | SpellDescription$ Text.\n\
 SVar:Next:DB$ Incubate | Amount$ Size\nSVar:Size:Remembered$Amount\nOracle:Text.";
const CUBS: &str = "Name:Test Cub Pack\nManaCost:0\nTypes:Instant\n\
 A:SP$ Token | TokenScript$ test_bear | TokenAmount$ 2 | TokenOwner$ You | SpellDescription$ Text.\nOracle:Text.";
const WAKE: &str = "Name:Test Walking Peak\nManaCost:0\nTypes:Instant\n\
 A:SP$ Animate | ValidTgts$ Land.YouCtrl | Types$ Creature | Power$ 2 | Toughness$ 3 | SpellDescription$ Text.\nOracle:Target land you control becomes a creature.";
const AWAY: &str = "Name:Test Earlier Eclipse\nManaCost:0\nTypes:Instant\n\
 A:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Exile | SpellDescription$ Text.\nOracle:Text.";

#[test]
fn count_only_this_event_including_tokens_and_animated_lands() {
    let mut sc = scene(EXILE_THEN_HATCH, &[CUBS, WAKE, AWAY]);
    sc.cards(
        A,
        Zone::Hand,
        &["Test Cub Pack", "Test Walking Peak", "Test Earlier Eclipse"],
    );
    let old = sc.card(A, Zone::Battlefield, "Test Bear");
    sc.card(A, Zone::Battlefield, "Test Bear");
    sc.card(B, Zone::Battlefield, "Test Bear");
    let mut s = Script::new(sc.build());
    s.cast("Test Earlier Eclipse").target_object(old).pass_all();
    s.cast("Test Cub Pack").pass_all();
    s.cast("Test Walking Peak").target("Island").pass_all();
    let id = s.find(A, Zone::Hand, "Test Hatch").unwrap();
    let text = card_model::describe::rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("exile all creatures") || text.contains("Exile all creatures"),
        "{text}"
    );
    assert!(
        text.contains("incubate X, where X is the number of permanents exiled this way"),
        "{text}"
    );
    s.cast("Test Hatch").pass_all();
    assert_eq!(s.st.zones.exile.len(), 4, "the two tokens no longer exist");
    let [capsule] = tokens(&s)[..] else {
        panic!("one capsule expected")
    };
    assert_eq!(s.st.object(capsule).counters_of(CounterKind::PlusOne), 5);
}
#[test]
fn incubating_zero_creates_a_transformable_token_and_positive_counts_are_replaceable() {
    for n in [0, 2] {
        let mut sc = scene(EXILE_THEN_HATCH, &[PLUS, TWICE]);
        sc.cards(A, Zone::Battlefield, &["Test Multiply", "Test Duplicate"]);
        for _ in 0..n {
            sc.card(B, Zone::Battlefield, "Test Bear");
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Hatch").pass_all();
        assert_eq!(tokens(&s).len(), 2);
        for id in tokens(&s) {
            assert!(chars(&s.st, id).has_subtype("Incubator"));
            assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), n * 2);
        }
        if n == 0 {
            s.activate("Test Capsule").pay().pass_all();
            assert_eq!(tokens(&s).len(), 1, "a 0/0 back face dies");
        }
    }
}
#[test]
fn a_melded_permanent_is_one_departure_even_when_both_cards_are_exiled() {
    let gate = "Name:Test North Tower\nManaCost:2 W\nTypes:Creature Angel\nPT:2/4\n\
 T:Mode$ Phase | Phase$ End of Turn | IsPresent$ Card.Self+YouCtrl+YouOwn | IsPresent2$ Creature.YouCtrl+YouOwn+namedTest South Tower | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Join | TriggerDescription$ Text.\n\
 SVar:Join:DB$ Meld | Primary$ Test North Tower | Secondary$ Test South Tower | Name$ Test Twin Citadel\n\
 MeldPair:Test South Tower\nAlternateMode:Meld\nOracle:Text.\nALTERNATE\n\
 Name:Test Twin Citadel\nManaCost:no cost\nTypes:Creature Angel\nPT:7/7\nOracle:";
    let mate = "Name:Test South Tower\nManaCost:1 W\nTypes:Creature Angel\nPT:1/2\nMeldPair:Test North Tower\nAlternateMode:Meld\nOracle:Text.";
    let mut sc = scene(EXILE_THEN_HATCH, &[gate, mate]);
    sc.turn(A, Step::PostcombatMain);
    sc.cards(
        A,
        Zone::Battlefield,
        &["Test North Tower", "Test South Tower"],
    );
    let mut s = Script::new(sc.build());
    s.pass_all().pass_all();
    let id = s.find(A, Zone::Battlefield, "Test Twin Citadel").unwrap();
    s.cast("Test Hatch").pass_all();
    assert_eq!(
        s.kind(),
        engine_core::ChoiceKind::OrderMeld {
            object: id,
            zone: Zone::Exile
        }
    );
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.respond(Response::Order(vec![1, 0]));
        assert_eq!(g.st.zones.exile.len(), 2);
        assert_eq!(
            g.st.object(tokens(g)[0]).counters_of(CounterKind::PlusOne),
            1
        );
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn incomplete_or_persistent_memory_is_not_a_local_exile_count() {
    for invalid in [
        EXILE_THEN_HATCH.replace("Destination$ Exile", "Destination$ Hand"),
        EXILE_THEN_HATCH.replace("Remembered$Amount", "Count$CardsInYourHand"),
        EXILE_THEN_HATCH
            .replace("Amount$ Size", "Amount$ Size | SubAbility$ Tail")
            .replace("Oracle:", "SVar:Tail:DB$ Draw | NumCards$ 1\nOracle:"),
    ] {
        let blockers = harness::forge_test_blockers(&invalid);
        assert!(
            blockers
                .iter()
                .any(|b| b.contains("remember:not forgotten")),
            "{blockers:?}"
        );
    }
}

// D-1336. CR 608.2c, 701.53a. The final transformation also sees
// pre-existing Incubators. Only the five new creations are doubled here.
#[test]
fn incubate_five_times_then_transform_all_of_yours() {
    let spell = CHOOSE
        .replace("Amount$ 2 |", "Amount$ 2 | Times$ 5 |")
        .replace(
            "Choices$ Incubator.token+YouCtrl | ChoiceTitle$ Text | Mandatory$ True",
            "Defined$ Valid Incubator.token+YouCtrl",
        );
    let mut sc = scene(&spell, &[MAKE, TWICE]);
    sc.card(A, Zone::Hand, "Test Nest Box");
    sc.card(A, Zone::Hand, "Test Duplicate");
    sc.card(B, Zone::Hand, "Test Nest Box");
    let mut s = Script::new(sc.build());
    s.cast("Test Nest Box").pass_all();
    s.pass().cast("Test Nest Box").pass_all();
    s.cast("Test Duplicate").pay().pass_all();
    s.cast("Test Hatch").pass_all();
    assert_eq!(tokens(&s).len(), 12);
    assert_eq!(s.count(|e| matches!(e, Event::Transformed { .. })), 11);
    assert_eq!(s.count(|e| matches!(e, Event::Replaced { .. })), 5);
    let mut power: Vec<_> = tokens(&s)
        .iter()
        .filter_map(|&id| chars(&s.st, id).power)
        .collect();
    power.sort();
    assert_eq!(power, [2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 5]);
}

#[test]
fn repeated_incubation_uses_the_announced_x_and_skips_zero() {
    let exarch = "Name:Test Hatch\nManaCost:X X U\nTypes:Creature Cleric\nPT:1/2\n\
        T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Any | Destination$ Battlefield | Execute$ Breed | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
        SVar:Breed:DB$ Incubate | Amount$ 3 | Times$ X\nSVar:X:Count$xPaid\nOracle:Text.";
    for x in [0, 1, 2] {
        let mut s = Script::new(scene(exarch, &[]).build());
        s.cast("Test Hatch").x(x).pay().pass_all();
        let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
        s.pass_all();
        assert_eq!(tokens(&s).len(), x as usize);
        assert!(
            tokens(&s)
                .iter()
                .all(|&id| s.st.object(id).counters_of(CounterKind::PlusOne) == 3)
        );
    }
}
