//! D-2527. CR 702.167, 602.5c and 707.10. Synthetic scripts.
use card_model::{CounterKind, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, layers::chars,
    mana::ManaType, player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FRONT: &str = "Test Quiet Workshop";
const BACK: &str = "Test Bell Array";
const BELL: &str = "Test Brass Key";
const ROCK: &str = "Test Glass Key";
const WORKSHOP: &str = "Name:Test Quiet Workshop\nManaCost:2\nTypes:Artifact\n\
K:Craft:U XMin2 ExileCtrlOrGrave<X/Permanent.Other+nonLand+hasAbility Activated/nonlands with activated abilities>\n\
SVar:X:Count$xPaid\nAlternateMode:DoubleFaced\nOracle:Craft with two or more nonlands with activated abilities {U}\n\nALTERNATE\n\n\
Name:Test Bell Array\nManaCost:no cost\nColors:blue\nTypes:Artifact\n\
S:Mode$ Continuous | AffectedDefined$ Self | EffectZone$ Battlefield | GainsAbilitiesOfDefined$ ExiledWith | GainsAbilitiesLimitPerTurn$ 1 | Description$ Text.\n\
T:Mode$ AbilityCast | ValidActivatingPlayer$ You | ValidSA$ SpellAbility.!ManaAbility | TriggerZones$ Battlefield | Execute$ Echo | TriggerDescription$ Text.\n\
SVar:Echo:DB$ CopySpellAbility | Defined$ TriggeredSpellAbility | MayChooseTarget$ True\n\
Oracle:Test Bell Array has each activated ability of the exiled cards used to craft it. You may activate each of those abilities only once each turn.\\nWhenever you activate an ability that isn't a mana ability, copy it. You may choose new targets for the copy.";
const KEY: &str = "Name:Test Brass Key\nManaCost:0\nTypes:Creature Bird\nPT:1/2\nK:Flying\n\
A:AB$ PutCounter | Cost$ 0 | Defined$ Self | CounterType$ P1P1 | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
const GLASS: &str = "Name:Test Glass Key\nManaCost:1\nTypes:Artifact\nA:AB$ Mana | Cost$ T | Produced$ G | SpellDescription$ Text.\nOracle:Text.";
const BLANK: &str =
    "Name:Test Paper Key\nManaCost:0\nTypes:Creature Bird\nPT:1/1\nK:Flying\nOracle:Flying";
const UNTAP: &str = "Name:Test Refresh Key\nManaCost:0\nTypes:Instant\nA:SP$ Untap | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Second Workshop\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | TargetType$ Activated | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Text.";
const CACHE: &str = "Name:Test Spare Drawer\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Card.faceUp | Origin$ Exile | ChangeNum$ 1 | Destination$ Graveyard | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                WORKSHOP, KEY, GLASS, BLANK, UNTAP, COPY, CACHE, SIGNAL, CYCLE,
            ],
            &[],
        ),
        2527,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 10);
    }
    sc.card(A, Battlefield, FRONT);
    sc.card(A, Battlefield, "Island");
    sc
}
fn offered(s: &Script, source: ObjectId) -> Vec<u32> {
    s.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::ActivateAbility {
                source: id,
                ability,
            } if *id == source => ability.gained_from,
            _ => None,
        })
        .collect()
}
fn craft(sc: Scenario, n: usize) -> Script {
    let mut s = Script::new(sc.build());
    s.activate(FRONT).pay();
    assert_eq!(s.kind(), ChoiceKind::CraftMaterials);
    s.respond(Response::Pick((0..n).collect())).pass_all();
    s
}
#[test]
fn mixed_materials_can_exceed_the_minimum_and_survive_replay() {
    let mut sc = scene();
    sc.card(A, Battlefield, BELL);
    sc.card(A, Graveyard, BELL);
    sc.card(A, Graveyard, ROCK);
    sc.card(A, Battlefield, "Test Paper Key");
    sc.card(B, Battlefield, BELL);
    sc.card(B, Graveyard, BELL);
    sc.card(A, Graveyard, "Island");
    let mut s = Script::new(sc.build());
    let source = s.find(A, Battlefield, FRONT).unwrap();
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("Craft with two or more nonlands with activated abilities {U}"),
        "{text}"
    );
    s.activate(FRONT).pay();
    assert_eq!(s.kind(), ChoiceKind::CraftMaterials);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 2, max: 3 });
    assert_eq!(s.options().len(), 3);
    s.respond(Response::Pick(vec![0, 1, 2]));
    assert_eq!(s.st.stack.last().unwrap().crafted_with.len(), 3);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        let array = g.find(A, Battlefield, BACK).unwrap();
        let c = chars(&g.st, array);
        assert!(!c.has(Keyword::Flying));
        assert_eq!(
            c.abilities
                .iter()
                .filter(|a| a.gained_from.is_some())
                .count(),
            3
        );
        assert_eq!(g.st.zones.exile.len(), 3);
        let view = player_view(&g.st, B);
        let shown = view.battlefield.iter().find(|o| o.id == array).unwrap();
        assert_eq!(shown.linked_choices.len(), 3);
        let ids = offered(g, array);
        assert_eq!(ids.len(), 2);
        assert_ne!(ids[0], ids[1]);
        g.activate(BACK).pay().pass_all().pass_all().pass_all();
        assert_eq!(g.st.object(array).counters_of(CounterKind::PlusOne), 2);
        assert_eq!(offered(g, array).len(), 1);
        g.activate(BACK).pay().pass_all().pass_all().pass_all();
        assert_eq!(g.st.object(array).counters_of(CounterKind::PlusOne), 4);
        assert!(offered(g, array).is_empty());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn the_source_and_ineligible_cards_never_complete_the_minimum() {
    let mut sc = scene();
    sc.card(A, Battlefield, BELL);
    sc.card(A, Graveyard, "Test Paper Key");
    sc.card(A, Graveyard, "Island");
    sc.card(B, Graveyard, BELL);
    let s = Script::new(sc.build());
    assert!(
        !s.has(
            |g, o| matches!(o, OptionDesc::ActivateAbility{source,..} if g.name(*source)==FRONT)
        )
    );
}
#[test]
fn activated_mana_is_also_limited_and_never_copied() {
    let mut sc = scene();
    sc.card(A, Battlefield, BELL);
    sc.card(A, Graveyard, ROCK);
    sc.card(A, Hand, "Test Refresh Key");
    let mut s = craft(sc, 2);
    let array = s.find(A, Battlefield, BACK).unwrap();
    s.tap(BACK, ManaType::Green);
    assert_eq!(s.st.activated_this_turn.len(), 1);
    assert!(s.st.stack.is_empty());
    s.cast("Test Refresh Key")
        .target_object(array)
        .pay()
        .pass_all();
    assert!(!s.st.object(array).tapped);
    assert!(!s.has(|_, o| matches!(o,OptionDesc::TapForMana {source,..} if *source==array)));
}
#[test]
fn malformed_or_disagreeing_materials_are_rejected() {
    for (from, to) in [
        ("XMin2", "XMin3"),
        ("XMin2", "XMin0"),
        ("Count$xPaid", "Count$YourTurn"),
        ("nonLand+hasAbility", "Land+hasAbility"),
        ("X/Permanent.", "2/Permanent."),
        (
            "GainsAbilitiesLimitPerTurn$ 1",
            "GainsAbilitiesLimitPerTurn$ 2",
        ),
        ("SpellAbility.!ManaAbility", "SpellAbility.ManaAbility"),
        (
            "ValidActivatingPlayer$ You",
            "ValidActivatingPlayer$ Opponent",
        ),
    ] {
        let changed = WORKSHOP.replace(from, to);
        assert_ne!(changed, WORKSHOP);
        assert!(!forge_test_blockers(&changed).is_empty(), "{to}");
    }
}

const SIGNAL: &str = "Name:Test Signal Arm\nManaCost:1\nTypes:Artifact\nA:AB$ LoseLife | Cost$ T | ValidTgts$ Player | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const CYCLE: &str =
    "Name:Test Loop Key\nManaCost:1\nTypes:Creature Fox\nPT:1/2\nK:Cycling:0\nOracle:Text.";

#[test]
fn a_copy_follows_the_same_material_payment_but_only_one_return_succeeds() {
    let mut sc = scene();
    sc.cards(A, Graveyard, &[BELL, BELL, ROCK]);
    sc.card(A, Hand, "Test Second Workshop");
    let mut s = Script::new(sc.build());
    s.activate(FRONT).pay().respond(Response::Pick(vec![0, 1]));
    let id = s.st.stack[0].id;
    s.cast("Test Second Workshop")
        .target_object(id)
        .pay()
        .pass_all();
    assert_eq!(s.st.stack[0].crafted_with, s.st.stack[1].crafted_with);
    s.pass_all();
    let array = s.find(A, Battlefield, BACK).unwrap();
    assert_eq!(offered(&s, array).len(), 2);
    s.pass_all();
    assert_eq!(s.find(A, Battlefield, BACK), Some(array));
    assert_eq!(offered(&s, array).len(), 2);
    assert_eq!(s.st.zones.exile.len(), 2);
    assert!(s.find(A, Graveyard, ROCK).is_some());
}

#[test]
fn a_material_must_still_be_in_exile_before_or_after_return() {
    for before in [true, false] {
        let mut sc = scene();
        sc.cards(A, Graveyard, &[BELL, BELL]);
        sc.card(A, Hand, "Test Spare Drawer");
        sc.card(A, Exile, BELL);
        let mut s = Script::new(sc.build());
        s.activate(FRONT).pay().respond(Response::Pick(vec![0, 1]));
        let paid = s.st.stack[0].crafted_with.clone();
        if !before {
            s.pass_all();
            let array = s.find(A, Battlefield, BACK).unwrap();
            assert_eq!(
                offered(&s, array),
                paid.iter().map(|id| id.0).collect::<Vec<_>>()
            );
        }
        s.cast("Test Spare Drawer")
            .target_object(paid[0])
            .pay()
            .pass_all();
        if before {
            s.pass_all();
        }
        let array = s.find(A, Battlefield, BACK).unwrap();
        assert_eq!(offered(&s, array), vec![paid[1].0]);
        assert!(s.find(A, Graveyard, BELL).is_some());
        assert_eq!(s.st.zones.exile.len(), 2);
        let shown = player_view(&s.st, A);
        assert_eq!(
            shown
                .battlefield
                .iter()
                .find(|o| o.id == array)
                .unwrap()
                .linked_choices
                .len(),
            1
        );
    }
}

#[test]
fn a_nonmana_activation_from_another_source_is_copied_and_may_change_targets() {
    let mut sc = scene();
    sc.cards(A, Graveyard, &[BELL, BELL]);
    let arm = sc.card(A, Battlefield, "Test Signal Arm");
    let mut s = Script::new(sc.build());
    s.activate(FRONT).pay();
    let ids = s
        .options()
        .iter()
        .enumerate()
        .filter_map(|(i, o)| matches!(o,OptionDesc::Card{card} if *card!=arm).then_some(i))
        .collect();
    s.respond(Response::Pick(ids)).pass_all();
    s.activate("Test Signal Arm")
        .target_player(B)
        .pay()
        .pass_all();
    assert!(matches!(s.kind(), ChoiceKind::NewTarget { .. }));
    assert_eq!(s.who(), A);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.target_player(A).pass_all();
        assert_eq!((g.st.player(A).life, g.st.player(B).life), (39, 40));
        g.pass_all();
        assert_eq!((g.st.player(A).life, g.st.player(B).life), (39, 39));
        assert!(g.st.stack.is_empty());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn a_hand_ability_qualifies_but_cannot_be_activated_on_the_battlefield() {
    let mut sc = scene();
    sc.cards(A, Graveyard, &[BELL, "Test Loop Key"]);
    sc.card(A, Hand, "Test Loop Key");
    let mut s = craft(sc, 2);
    let array = s.find(A, Battlefield, BACK).unwrap();
    assert_eq!(offered(&s, array).len(), 1);
    let before = s.st.zones.hands[A.index()].len();
    s.activate("Test Loop Key")
        .pay()
        .pass_all()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.zones.hands[A.index()].len(), before + 1);
}

#[test]
fn identical_mana_grants_do_not_merge_and_each_recovers_on_the_next_turn() {
    let mut sc = scene();
    sc.cards(A, Graveyard, &[ROCK, ROCK]);
    sc.cards(A, Hand, &["Test Refresh Key"; 2]);
    let mut s = craft(sc, 2);
    let array = s.find(A, Battlefield, BACK).unwrap();
    let ways = |g: &Script| {
        g.options()
            .iter()
            .filter(|o| matches!(o,OptionDesc::TapForMana{source,..} if *source==array))
            .count()
    };
    assert_eq!(ways(&s), 2);
    for left in [1, 0] {
        s.tap(BACK, ManaType::Green);
        s.cast("Test Refresh Key")
            .target_object(array)
            .pay()
            .pass_all();
        assert_eq!(ways(&s), left);
    }
    for _ in 0..80 {
        if s.st.turn.active == B && s.kind() == ChoiceKind::Priority && s.who() == A {
            break;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(Vec::new()))
            }
            k => panic!("{k:?}"),
        };
    }
    assert_eq!(s.st.turn.active, B);
    assert_eq!(ways(&s), 2);
}
