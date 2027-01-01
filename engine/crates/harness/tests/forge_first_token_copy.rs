//! D-1416. One optional replacement across a creator's first token event each turn.
use card_model::{CounterKind as K, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const HAT: &str = "Test Copper Helm";
const HELM: &str = "Name:Test Copper Helm\nManaCost:0\nTypes:Artifact Equipment\nK:Equip:0\n\
R:Event$ CreateToken | ActiveZones$ Battlefield | IsPresent$ Card.Self+AttachedTo Creature | CheckSVar$ Made | SVarCompare$ EQ0 | ValidPlayer$ You | Optional$ True | Layer$ Copy | ReplaceWith$ Twin | Description$ Text.\n\
SVar:Twin:DB$ ReplaceToken | Type$ ReplaceToken | ValidChoices$ Card.EquippedBy | TokenScript$ Chosen\n\
SVar:Made:Count$ThisTurnEntered_Battlefield_Card.tokenCreated+YouOwn\nOracle:Text.";
const FOX: &str =
    "Name:Test Copper Fox\nManaCost:0\nTypes:Creature Fox\nPT:2/3\nK:Reach\nOracle:Reach";
const OWL: &str =
    "Name:Test Copper Owl\nManaCost:0\nTypes:Creature Bird\nPT:1/2\nK:Flying\nOracle:Flying";
const BOX: &str = "Name:Test Tapped Box\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenAmount$ 2 | TokenScript$ test_box | TokenOwner$ You | TokenTapped$ True | SpellDescription$ Text.\nOracle:Text.";
const PAIR: &str = "Name:Test Harsh Winter\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenAmount$ 1 | TokenScript$ test_ice,test_box | TokenOwner$ You | SpellDescription$ Text.\nOracle:Text.";
const FADE: &str = "Name:Test Dust Cloud\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenScript$ test_dust | TokenOwner$ You | SpellDescription$ Text.\nOracle:Text.";
const EXTRA: &str = "Name:Test Additional Ice\nManaCost:2\nTypes:Enchantment\nR:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | ReplaceWith$ Add | Description$ Text.\nSVar:Add:DB$ ReplaceToken | Type$ AddToken | Amount$ 1 | TokenScript$ test_ice\nOracle:Text.";
const DOUBLE: &str = "Name:Test Animal Mirror\nManaCost:2\nTypes:Enchantment\nR:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Creature.YouCtrl | ReplaceWith$ More | Description$ Text.\nSVar:More:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
const MIRROR: &str = "Name:Test Quick Mirror\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Permanent.YouCtrl | TargetType$ Spell | SpellDescription$ Text.\nOracle:Copy target permanent spell you control.";
const GROUP: &str = "Name:Test Many Reflections\nManaCost:0\nTypes:Sorcery\nA:SP$ CopyPermanent | ValidTgts$ Player | Defined$ Valid Creature.TargetedPlayerCtrl | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Copper Copy\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const GIFT: &str = "Name:Test Traveling Fox\nManaCost:2\nTypes:Creature Fox\nPT:1/3\n\
R:Event$ Moved | ValidCard$ Card.Self | Destination$ Battlefield | ReplaceWith$ Ask | Layer$ Control | Description$ Text.\n\
SVar:Ask:DB$ ChoosePlayer | Defined$ You | Choices$ Player.Opponent | ChoiceTitle$ Choose an opponent | AILogic$ Curse | SubAbility$ Send\n\
SVar:Send:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Battlefield | Defined$ ReplacedCard | GainControl$ ChosenPlayer\nOracle:Text.";
const TOKENS: [(&str, &str); 3] = [
    (
        "test_box",
        "Name:Test Box\nManaCost:no cost\nTypes:Artifact\nOracle:",
    ),
    (
        "test_ice",
        "Name:Test Ice\nManaCost:no cost\nTypes:Artifact\nOracle:",
    ),
    (
        "test_dust",
        "Name:Test Dust\nManaCost:no cost\nTypes:Creature Spirit\nPT:0/0\nOracle:",
    ),
];
const CREATURE: &str = "Test Copper Fox";
const MIXED: &str = "Test Harsh Winter";
const TAPPED: &str = "Test Tapped Box";
fn scene(equip: bool) -> (Scenario, ObjectId, ObjectId) {
    assert_eq!(forge_test_blockers(HELM), Vec::<String>::new());
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                HELM, FOX, OWL, BOX, PAIR, FADE, EXTRA, DOUBLE, MIRROR, GROUP, COPY, GIFT,
            ],
            &TOKENS,
        ),
        1416,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    let host = sc.card(A, Battlefield, CREATURE);
    sc.counters(host, K::PlusOne, 4);
    let hat = sc.card(A, Battlefield, HAT);
    if equip {
        sc.attach(hat, host);
    }
    sc.cards(A, Hand, &[TAPPED, MIXED]);
    (sc, host, hat)
}
fn tokens(s: &Script) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.st.object(id).is_token && s.st.object(id).owner == A)
        .collect()
}
fn copied(s: &Script) -> usize {
    tokens(s)
        .into_iter()
        .filter(|&id| chars(&s.st, id).name == CREATURE)
        .count()
}
fn accept(s: &mut Script, id: ObjectId) {
    assert_eq!(s.kind(), ChoiceKind::CopyEquippedInstead);
    assert_eq!(s.who(), A);
    s.pick("copy equipped creature", |_, o| {
        *o == OptionDesc::Card { card: id }
    });
}
#[test]
fn copy_copiable_values_and_preserve_tapped_then_exhaust_the_turn() {
    let (sc, host, hat) = scene(true);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(hat)).join(" ");
    assert!(
        text.contains("first time") && text.contains("copies of equipped creature"),
        "{text}"
    );
    s.cast(TAPPED).pass_all();
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for s in [&mut s, &mut replay] {
        accept(s, host);
        assert_eq!(copied(s), 2);
        for id in tokens(s) {
            assert!(s.st.object(id).tapped);
            assert_eq!(chars(&s.st, id).power, Some(2));
        }
        s.cast(MIXED).pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(copied(s), 2);
        assert_eq!(tokens(s).len(), 4);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn declining_and_creating_before_equipping_consume_the_first_event_even_if_the_token_dies() {
    for equipped in [true, false] {
        let (mut sc, host, _) = scene(equipped);
        sc.card(A, Hand, "Test Dust Cloud");
        let mut s = Script::new(sc.build());
        s.cast("Test Dust Cloud").pass_all();
        if equipped {
            s.pick("decline", |_, o| *o == OptionDesc::Decline);
        } else {
            s.activate(HAT).target_object(host).pass_all();
        }
        assert!(tokens(&s).is_empty());
        s.cast(MIXED).pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(copied(&s), 0);
        for _ in 0..80 {
            if s.st.turn.active == B && s.who() == A {
                break;
            }
            s.pass();
        }
        assert_eq!(s.st.turn.active, B);
        s.cast(TAPPED).pass_all();
        accept(&mut s, host);
        assert_eq!(copied(&s), 2);
    }
}
#[test]
fn the_choice_applies_to_all_kinds_and_new_kinds_can_be_doubled() {
    for first in [HAT, "Test Additional Ice"] {
        let (mut sc, host, _) = scene(true);
        sc.card(A, Battlefield, "Test Additional Ice");
        let mut s = Script::new(sc.build());
        s.cast(MIXED).pass_all();
        s.pick(
            "first replacement",
            |s, o| matches!(o,OptionDesc::Replacement{source,..} if s.name(*source)==first),
        );
        accept(&mut s, host);
        assert_eq!(tokens(&s).len(), 3);
        assert_eq!(copied(&s), if first == HAT { 2 } else { 3 });
    }
    let (mut sc, host, _) = scene(true);
    sc.card(A, Battlefield, "Test Animal Mirror");
    let mut s = Script::new(sc.build());
    s.cast(MIXED).pass_all();
    accept(&mut s, host);
    assert_eq!(copied(&s), 4);
}
#[test]
fn an_opponents_creation_and_a_permanent_spell_copy_do_not_count() {
    let (mut sc, host, _) = scene(true);
    sc.card(B, Hand, MIXED);
    sc.cards(A, Hand, &["Test Copper Owl", "Test Quick Mirror"]);
    let mut s = Script::new(sc.build());
    s.pass().cast(MIXED).pass_all();
    s.cast("Test Copper Owl")
        .cast("Test Quick Mirror")
        .target("Test Copper Owl")
        .pass_all()
        .pass_all()
        .pass_all();
    assert_eq!(tokens(&s).len(), 1);
    s.cast(MIXED).pass_all();
    accept(&mut s, host);
    assert_eq!(copied(&s), 2);
}
#[test]
fn simultaneous_copies_of_different_models_get_one_choice() {
    let (mut sc, host, hat) = scene(true);
    sc.card(A, Hand, "Test Many Reflections");
    sc.cards(B, Battlefield, &["Test Copper Owl", CREATURE]);
    let mut s = Script::new(sc.build());
    s.cast("Test Many Reflections").target_player(B).pass_all();
    accept(&mut s, host);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(copied(&s), 2);
    assert_eq!(
        s.events
            .iter()
            .filter(|e| matches!(e,Event::Replaced{source} if *source==hat))
            .count(),
        1
    );
}
#[test]
fn reject_other_counts_sources_and_copy_instructions() {
    for (from, to) in [
        ("EQ0", "LE1"),
        ("Optional$ True", "Optional$ False"),
        ("Card.EquippedBy", "Card.Self"),
        ("Layer$ Copy", "Layer$ Other"),
        ("+YouOwn", "+YouCtrl"),
        ("AttachedTo Creature", "AttachedTo Permanent"),
        ("ValidPlayer$ You", "ValidPlayer$ Opponent"),
    ] {
        assert!(
            !forge_test_blockers(&HELM.replace(from, to)).is_empty(),
            "{to}"
        );
    }
}

#[test]
fn a_copy_entering_under_another_players_control_counts_for_its_creator() {
    let (mut sc, _, hat) = scene(true);
    let gift = sc.card(A, Battlefield, "Test Traveling Fox");
    sc.attach(hat, gift);
    sc.card(A, Hand, "Test Copper Copy");
    let original = sc.card(B, Battlefield, "Test Copper Owl");
    let mut s = Script::new(sc.build());
    s.cast("Test Copper Copy")
        .target_object(original)
        .pass_all();
    accept(&mut s, gift);
    s.pick("recipient", |_, o| *o == OptionDesc::Player { player: B });
    assert_eq!(tokens(&s).len(), 1);
    let c = chars(&s.st, tokens(&s)[0]);
    assert_eq!(c.name, "Test Traveling Fox");
    assert_eq!(c.controller, B);
    s.cast(MIXED).pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(tokens(&s).len(), 3);
}

// D-1340. An optional replacement may offer several fixed templates.
const WILD: &str = "Name:Test Shifting Woods\nManaCost:2\nTypes:Enchantment\n\
 R:Event$ CreateToken | ActiveZones$ Battlefield | ValidPlayer$ You | ReplaceWith$ Ask | Optional$ True | Description$ Text.\n\
 SVar:Ask:DB$ GenericChoice | Choices$ One,Two\n\
 SVar:One:DB$ ReplaceToken | Type$ ReplaceToken | TokenScript$ test_wolf\n\
 SVar:Two:DB$ ReplaceToken | Type$ ReplaceToken | TokenScript$ test_bear\nOracle:Text.";
const WOLF: &str =
    "Name:Test Wolf\nManaCost:no cost\nTypes:Creature Wolf\nPT:3/3\nK:Haste\nOracle:Haste";
const BEAR: &str =
    "Name:Test Bear\nManaCost:no cost\nTypes:Creature Bear\nPT:4/2\nK:Vigilance\nOracle:Vigilance";
fn woods() -> (Scenario, ObjectId) {
    let mut defs = TOKENS.to_vec();
    defs.extend([("test_wolf", WOLF), ("test_bear", BEAR)]);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[WILD, BOX, PAIR, FOX, OWL, DOUBLE, EXTRA, GROUP], &defs),
        1340,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    let source = sc.card(A, Battlefield, "Test Shifting Woods");
    sc.cards(A, Hand, &[TAPPED, MIXED, "Test Many Reflections"]);
    (sc, source)
}
fn instead(s: &mut Script, index: u8) {
    assert_eq!(s.kind(), ChoiceKind::ChooseTokensInstead);
    assert_eq!(s.who(), A);
    assert_eq!(s.options().len(), 3);
    s.pick("choose a template",|_,o|matches!(o, OptionDesc::Instruction{index:i,text} if *i==index && text.contains(if index==0{"Wolf"}else{"Bear"})));
}
#[test]
fn choose_a_template_for_every_token_without_changing_tapped_or_later_choices() {
    let (sc, id) = woods();
    let mut s = Script::new(sc.build());
    let text = card_model::describe::rules_text_in(s.st.card_def(id), &|key| {
        s.st.catalog.find(key).map(|i| s.st.catalog.get(i))
    })
    .join(" ");
    assert!(
        text.contains("Wolf")
            && text.contains("haste")
            && text.contains("Bear")
            && text.contains("vigilance"),
        "{text}"
    );
    s.cast(TAPPED).pass_all();
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for s in [&mut s, &mut replay] {
        instead(s, 0);
        assert_eq!(tokens(s).len(), 2);
        for id in tokens(s) {
            assert!(s.st.object(id).tapped && chars(&s.st, id).has_subtype("Wolf"));
        }
        s.cast(MIXED).pass_all();
        instead(s, 1);
        assert_eq!(tokens(s).len(), 4);
        assert_eq!(
            tokens(s)
                .into_iter()
                .filter(|&id| chars(&s.st, id).has_subtype("Bear"))
                .count(),
            2
        );
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn decline_once_for_a_mixed_event_and_leave_the_original_tokens() {
    let (mut sc, id) = woods();
    sc.card(B, Hand, TAPPED);
    let mut s = Script::new(sc.build());
    s.cast(MIXED).pass_all();
    s.pick("decline", |_, o| *o == OptionDesc::Decline);
    assert_eq!(tokens(&s).len(), 2);
    assert!(
        s.find(A, Battlefield, "Test Box").is_some()
            && s.find(A, Battlefield, "Test Ice").is_some()
    );
    assert_eq!(
        s.count(|e| matches!(e,Event::Replaced{source}if *source==id)),
        0
    );
    s.pass().cast(TAPPED).pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.find(B, Battlefield, "Test Box").is_some());
}
#[test]
fn simultaneous_different_copies_lose_their_original_values_together() {
    let (mut sc, id) = woods();
    sc.cards(B, Battlefield, &["Test Copper Owl", CREATURE]);
    let mut s = Script::new(sc.build());
    s.cast("Test Many Reflections").target_player(B).pass_all();
    instead(&mut s, 1);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(
        s.count(|e| matches!(e,Event::Replaced{source}if *source==id)),
        1
    );
    let made = tokens(&s);
    assert_eq!(made.len(), 2);
    for token in made {
        let c = chars(&s.st, token);
        assert!(c.has_subtype("Bear"));
        assert_eq!(c.power, Some(4));
        assert!(!c.has_subtype("Fox") && !c.has_subtype("Bird"));
    }
}
#[test]
fn replacement_order_changes_which_tokens_become_creatures() {
    for extra_first in [true, false] {
        let (mut sc, woods) = woods();
        let extra = sc.card(A, Battlefield, "Test Additional Ice");
        let first = if extra_first { extra } else { woods };
        let mut s = Script::new(sc.build());
        s.cast(MIXED).pass_all();
        s.pick(
            "choose replacement",
            |_, o| matches!(o,OptionDesc::Replacement{source,..}if *source==first),
        );
        instead(&mut s, 0);
        let made = tokens(&s);
        assert_eq!(made.len(), 3);
        assert_eq!(
            made.iter()
                .filter(|&&id| chars(&s.st, id).has_subtype("Wolf"))
                .count(),
            if extra_first { 3 } else { 2 }
        );
    }
    let (mut sc, _) = woods();
    sc.card(A, Battlefield, "Test Animal Mirror");
    let mut s = Script::new(sc.build());
    s.cast(MIXED).pass_all();
    instead(&mut s, 1);
    assert_eq!(tokens(&s).len(), 4);
}
#[test]
fn refuse_nonuniform_or_unrecognized_template_choices() {
    for (x, y) in [
        ("ValidPlayer$ You", "ValidPlayer$ Opponent"),
        ("One,Two", "One"),
        ("One,Two", "One,Two,One"),
        ("test_wolf", "test_wolf,test_bear"),
        ("test_wolf", "Chosen"),
        ("Type$ ReplaceToken", "Type$ AddToken"),
        ("Optional$ True", "Optional$ False"),
        (
            "Choices$ One,Two",
            "Choices$ One,Two | Condition$ PlayerTurn",
        ),
    ] {
        assert!(
            !forge_test_blockers(&WILD.replace(x, y)).is_empty(),
            "{x} -> {y}"
        );
    }
}

// D-1857. The player may choose any other creature without targeting.
const WEAVER: &str = "Name:Test Copper Weaver\nManaCost:0\nTypes:Creature Human\nPT:2/3\n\
R:Event$ CreateToken | ActiveZones$ Battlefield | CheckSVar$ Made | SVarCompare$ EQ0 | ValidPlayer$ You | PlayerTurn$ True | Optional$ True | Layer$ Copy | ReplaceWith$ Twin | Description$ Text.\n\
SVar:Twin:DB$ ReplaceToken | Type$ ReplaceToken | ValidChoices$ Creature.Other | TokenScript$ Chosen\n\
SVar:Made:Count$ThisTurnEntered_Battlefield_Card.tokenCreated+YouOwn\nOracle:Text.";
const WEB: &str = "Test Copper Weaver";
const SHADE: &str =
    "Name:Test Copper Shade\nManaCost:0\nTypes:Creature Shade\nPT:3/1\nK:Shroud\nOracle:Shroud";

fn weave() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[WEAVER, FOX, SHADE, PAIR, BOX, FADE, DOUBLE], &TOKENS),
        1857,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 7);
    }
    sc.cards(A, Hand, &[MIXED, TAPPED, "Test Dust Cloud"]);
    sc
}

#[test]
fn cr_707_2_one_choice_of_an_opposing_creature_replaces_the_whole_group() {
    for tapped in [false, true] {
        let mut sc = weave();
        let source = sc.card(A, Battlefield, WEB);
        let fox = sc.card(A, Battlefield, CREATURE);
        let other = sc.card(B, Battlefield, "Test Copper Shade");
        sc.counters(other, K::PlusOne, 2);
        if !tapped {
            sc.card(A, Battlefield, "Test Animal Mirror");
        }
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(source)).join(" ");
        assert!(
            words.contains("during each of your turns")
                && words.contains("choose another creature"),
            "{words}"
        );
        s.cast(if tapped { TAPPED } else { MIXED }).pass_all();
        assert_eq!(s.kind(), ChoiceKind::CopyOtherCreatureInstead);
        assert_eq!(s.who(), A);
        assert_eq!(s.options().len(), 3);
        for id in [fox, other] {
            assert!(s.options().contains(&OptionDesc::Card { card: id }));
        }
        assert!(!s.options().contains(&OptionDesc::Card { card: source }));
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pick("shrouded creature", |_, o| {
                *o == OptionDesc::Card { card: other }
            });
            assert_eq!(tokens(g).len(), if tapped { 2 } else { 4 });
            for id in tokens(g) {
                assert_eq!(chars(&g.st, id).name, "Test Copper Shade");
                assert_eq!(chars(&g.st, id).power, Some(3));
                assert_eq!(g.st.object(id).tapped, tapped);
            }
            g.cast(if tapped { MIXED } else { TAPPED }).pass_all();
            assert_eq!(g.kind(), ChoiceKind::Priority);
            assert_eq!(tokens(g).len(), if tapped { 4 } else { 6 });
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn an_earlier_creation_counts_even_if_the_token_died_or_the_source_arrived_later() {
    for early in [true, false] {
        let mut sc = weave();
        sc.card(A, if early { Battlefield } else { Hand }, WEB);
        sc.card(B, Battlefield, CREATURE);
        let mut s = Script::new(sc.build());
        s.cast("Test Dust Cloud").pass_all();
        if early {
            s.pick("no", |_, o| *o == OptionDesc::Decline);
        } else {
            s.cast(WEB).pass_all();
        }
        assert!(tokens(&s).is_empty());
        s.cast(MIXED).pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(tokens(&s).len(), 2);
        assert_eq!(copied(&s), 0);
    }
}

#[test]
fn the_source_alone_and_an_opponents_turn_give_no_offer() {
    for your_turn in [false, true] {
        let mut sc = weave();
        sc.card(A, Battlefield, WEB);
        if !your_turn {
            sc.card(B, Battlefield, CREATURE);
            sc.turn(B, Step::PostcombatMain);
        }
        let mut s = Script::new(sc.build());
        if !your_turn {
            s.pass();
        }
        s.cast(TAPPED).pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(tokens(&s).len(), 2);
        assert_eq!(copied(&s), 0);
    }
}

#[test]
fn reject_other_creators_histories_and_copy_models() {
    for bad in [
        WEAVER.replace("PlayerTurn$ True | ", ""),
        WEAVER.replace("PlayerTurn$ True", "PlayerTurn$ False"),
        WEAVER.replace("YouOwn", "YouCtrl"),
        WEAVER.replace("Creature.Other", "Creature"),
        WEAVER.replace("Optional$ True", "Optional$ False"),
        WEAVER.replace("ValidPlayer$ You", "ValidPlayer$ Opponent"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
