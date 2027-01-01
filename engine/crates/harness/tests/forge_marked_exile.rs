//! D-373. See docs/rules-notes/d373-marked-exile.md. Synthetic fixtures.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Exile, Graveyard, Hand, Library},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WATCH: &str = "Name:Test Pale Keeper\nManaCost:1\nTypes:Creature Fox\nPT:1/3\n\
 R:Event$ Moved | ActiveZones$ Battlefield | Destination$ Graveyard | ValidCard$ Card.!token+OppOwn | ReplaceWith$ Store | Description$ Text.\n\
 SVar:Store:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard | WithCountersType$ VOID\n\
 A:AB$ ChooseCard | Cost$ T Sac<1/CARDNAME> | Defined$ You | Amount$ 1 | Mandatory$ True | ChoiceTitle$ Choose one | Choices$ Card.OppOwn+counters_GE1_VOID | ChoiceZone$ Exile | SubAbility$ Offer | SpellDescription$ Text.\n\
 SVar:Offer:DB$ Effect | StaticAbilities$ Loan | RememberObjects$ ChosenCard | ForgetOnMoved$ Exile\n\
 SVar:Loan:Mode$ Continuous | MayPlay$ True | MayPlayWithoutManaCost$ True | Affected$ Card.IsRemembered | AffectedZone$ Exile | Description$ Text.\nOracle:Text.";
const TOSS: &str = "Name:Test Cold Wind\nManaCost:0\nTypes:Instant\nA:SP$ Discard | Mode$ Random | ValidTgts$ Player | NumCards$ 1 | SpellDescription$ Text.\nOracle:Target player discards a card at random.";
const MILL: &str = "Name:Test Spare Page\nManaCost:0\nTypes:Instant\nA:SP$ Mill | ValidTgts$ Opponent | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const GIFT: &str = "Name:Test Warm Tea\nManaCost:7 U\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const OWL: &str = "Name:Test Small Owl\nManaCost:8\nTypes:Creature Bird\nPT:2/2\nOracle:Text.";
const SLAY: &str = "Name:Test Last Feather\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const BELL: &str = "Name:Test Silver Bell\nManaCost:2\nTypes:Enchantment\n\
 T:Mode$ Discarded | ValidCard$ Creature.OppOwn | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.\n\
 T:Mode$ ChangesZone | ValidCard$ Creature | Origin$ Battlefield | Destination$ Graveyard | Execute$ Two | TriggerDescription$ Text.\n\
 SVar:Gain:DB$ GainLife | LifeAmount$ 1\nSVar:Two:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";
const SUMMON: &str = "Name:Test Mist Veil\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenScript$ w_1_1_test_mist | TokenOwner$ You | SpellDescription$ Text.\nOracle:Text.";
const TOKENS: [(&str, &str); 1] = [(
    "w_1_1_test_mist",
    "Name:Test Mist Token\nManaCost:no cost\nTypes:Creature Spirit\nPT:1/1\nOracle:Text.",
)];

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[WATCH, TOSS, MILL, GIFT, OWL, SLAY, BELL, SUMMON], &TOKENS),
        373,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, "Test Pale Keeper");
    sc
}
fn mark(sc: &mut Scenario, owner: PlayerId, name: &str) -> ObjectId {
    let id = sc.card(owner, Exile, name);
    sc.counters(id, CounterKind::VOID, 1);
    id
}
fn exiled(s: &Script, name: &str) -> ObjectId {
    let id = s.find(B, Exile, name).expect("exiled card");
    assert_eq!(s.st.object(id).counters_of(CounterKind::VOID), 1);
    id
}
#[test]
fn discarding_still_triggers_and_milling_also_marks_the_card() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Silver Bell");
    sc.cards(A, Hand, &["Test Cold Wind", "Test Spare Page"]);
    sc.card(B, Hand, "Test Small Owl");
    sc.card(B, Library, "Test Warm Tea");
    let mut s = Script::new(sc.build());
    let keeper = s.find(A, Battlefield, "Test Pale Keeper").unwrap();
    let text = rules_text(s.st.card_def(keeper)).join(" ");
    assert!(
        text.contains("void counter")
            && text.contains("play that card without paying its mana cost")
            && text.contains("this turn"),
        "{text}"
    );
    s.cast("Test Cold Wind").target_player(B).pass_all();
    exiled(&s, "Test Small Owl");
    assert!(s.find(A, Graveyard, "Test Cold Wind").is_some());
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 21);
    s.cast("Test Spare Page").target_player(B).pass_all();
    exiled(&s, "Test Warm Tea");
}
#[test]
fn creatures_that_go_to_exile_do_not_die_or_keep_their_old_counters() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Silver Bell");
    let owl = sc.card(B, Battlefield, "Test Small Owl");
    sc.counters(owl, CounterKind::PlusOne, 2);
    sc.card(A, Hand, "Test Last Feather");
    let mut s = Script::new(sc.build());
    s.cast("Test Last Feather").target_object(owl).pass_all();
    let card = exiled(&s, "Test Small Owl");
    assert_ne!(card, owl);
    assert_eq!(s.st.object(card).counters_of(CounterKind::PlusOne), 0);
    assert!(s.st.stack.is_empty());
}
#[test]
fn tokens_die_normally_while_the_resolved_spell_card_is_marked() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Silver Bell");
    sc.card(B, Hand, "Test Mist Veil");
    sc.card(A, Hand, "Test Last Feather");
    let mut s = Script::new(sc.build());
    s.pass().cast("Test Mist Veil").pass_all();
    exiled(&s, "Test Mist Veil");
    let token = s.find(B, Battlefield, "Test Mist Token").unwrap();
    s.cast("Test Last Feather").target_object(token).pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert!(s.find(B, Exile, "Test Mist Token").is_none());
    s.pass_all();
    assert_eq!(s.st.player(A).life, 22);
}
#[test]
fn opponent_owned_markers_from_any_source_are_chosen_only_on_resolution() {
    let mut sc = scene();
    let tea = mark(&mut sc, B, "Test Warm Tea");
    let owl = mark(&mut sc, B, "Test Small Owl");
    mark(&mut sc, A, "Test Small Owl");
    sc.card(B, Exile, "Test Warm Tea");
    let mut s = Script::new(sc.build());
    assert!(!s.can_cast_with("Test Warm Tea"));
    s.activate("Test Pale Keeper").pay();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.find(A, Graveyard, "Test Pale Keeper").is_some());
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    assert_eq!(s.options().len(), 2);
    assert!(s.has(|_, o| matches!(o,OptionDesc::Card{card} if *card==owl)));
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pick(
        "marked spell",
        |_, o| matches!(o,OptionDesc::Card{card} if *card==tea),
    );
    assert!(!s.can_cast_with("Test Small Owl"));
    assert!(!s.can_cast("Test Warm Tea"));
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.cast_with("Test Warm Tea");
    let spell = s.st.stack.last().unwrap();
    assert_eq!(spell.controller, A);
    assert_eq!(s.st.object(spell.id).owner, B);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 23);
    assert!(s.find(B, Graveyard, "Test Warm Tea").is_some());
    assert!(!s.can_cast_with("Test Warm Tea"));
}
#[test]
fn empty_choice_still_allows_activation_and_sacrifice() {
    let mut sc = scene();
    mark(&mut sc, A, "Test Warm Tea");
    let id = sc.card(B, Exile, "Test Warm Tea");
    sc.counters(id, CounterKind::CHARGE, 1);
    let mut s = Script::new(sc.build());
    s.activate("Test Pale Keeper").pay().pass_all();
    assert!(s.find(A, Graveyard, "Test Pale Keeper").is_some());
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
    assert!(!s.can_cast_with("Test Warm Tea"));
}
#[test]
fn playing_a_land_respects_the_normal_limit_and_turn() {
    for (active, used) in [(A, false), (A, true), (B, false)] {
        let mut sc = scene();
        sc.turn(active, Step::PrecombatMain);
        let forest = mark(&mut sc, B, "Forest");
        if used {
            sc.card(A, Hand, "Island");
        }
        let mut s = Script::new(sc.build());
        if used {
            s.pick("use the land play", |_, o| {
                matches!(o, OptionDesc::PlayLand { .. })
            });
        }
        if active == B {
            s.pass();
        }
        s.activate("Test Pale Keeper").pay().pass_all();
        if active == B {
            s.pass();
        }
        assert_eq!(s.who(), A);
        let legal = s.has(|_, o| matches!(o,OptionDesc::PlayLand{card,..} if *card==forest));
        assert_eq!(legal, active == A && !used);
        if legal {
            s.pick("play from exile", |_, o| {
                matches!(o, OptionDesc::PlayLand { .. })
            });
            assert_eq!(s.st.player(A).lands_played_this_turn, 1);
            assert!(s.find(B, Battlefield, "Forest").is_some());
        }
    }
}
#[test]
fn a_free_creature_still_needs_normal_timing() {
    let mut sc = scene();
    sc.turn(A, Step::End);
    mark(&mut sc, B, "Test Small Owl");
    let mut s = Script::new(sc.build());
    s.activate("Test Pale Keeper").pay().pass_all();
    assert!(!s.can_cast_with("Test Small Owl"));
}
#[test]
fn unsupported_filters_and_extra_parameters_are_rejected() {
    assert!(
        forge_test_blockers(WATCH).is_empty(),
        "{:?}",
        forge_test_blockers(WATCH)
    );
    for (from, to) in [
        ("WithCountersType$ VOID", "WithCountersType$ OTHER"),
        (
            "WithCountersType$ VOID",
            "WithCountersType$ VOID | WithCountersAmount$ 2",
        ),
        ("Card.OppOwn", "Card.YouOwn"),
        ("counters_GE1_VOID", "counters_GE2_VOID"),
        ("Amount$ 1", "Amount$ 2"),
        ("Mandatory$ True", "Mandatory$ False"),
        ("ForgetOnMoved$ Exile", "ForgetOnMoved$ Hand"),
        ("ChosenCard", "Targeted"),
        (
            "MayPlayWithoutManaCost$ True",
            "MayPlayWithoutManaCost$ False",
        ),
        (
            "AffectedZone$ Exile",
            "AffectedZone$ Exile | Condition$ Metalcraft",
        ),
    ] {
        assert!(
            !forge_test_blockers(&WATCH.replace(from, to)).is_empty(),
            "{to}"
        );
    }
}

#[test]
fn two_replacements_mark_the_card_only_once_and_every_view_can_see_it() {
    let mut sc = scene();
    let second = sc.card(A, Battlefield, "Test Pale Keeper");
    let owl = sc.card(B, Battlefield, "Test Small Owl");
    sc.card(A, Hand, "Test Last Feather");
    let mut s = Script::new(sc.build());
    s.cast("Test Last Feather").target_object(owl).pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::ChooseReplacement, B));
    let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
    s.pick(
        "second replacement",
        |_, o| matches!(o,OptionDesc::Replacement{source,..}if *source==second),
    );
    let card = exiled(&s, "Test Small Owl");
    for p in [A, B] {
        let view = engine_core::player_view(&s.st, p);
        assert_eq!(
            view.exile.iter().find(|o| o.id == card).unwrap().counters,
            [(CounterKind::VOID, 1)]
        );
    }
}
