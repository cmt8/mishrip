//! D-2234. See docs/rules-notes/d2234-random-linked-spell.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response,
    actions::move_object,
    stack::StackKind,
    testing::Scenario,
    turn::Step,
    zones::{LibraryPosition, Zone::*},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Autumn Archive";
const HOST:&str="Name:Test Autumn Archive
ManaCost:3
Types:Artifact
T:Mode$ SpellCast | ValidCard$ Instant.wasCastFromTheirHand,Sorcery.wasCastFromTheirHand | Execute$ Watch | TriggerZones$ Battlefield
SVar:Watch:DB$ Effect | ReplacementEffects$ End | RememberObjects$ TriggeredCard
SVar:End:Event$ Moved | ValidCard$ Card.IsRemembered | Origin$ Stack | Destination$ Graveyard | Fizzle$ False | ReplaceWith$ Store
SVar:Store:DB$ ChangeZone | Defined$ ReplacedCard | Origin$ Stack | Destination$ Exile | ExiledWithEffectSource$ True | SubAbility$ Stop
SVar:Stop:DB$ ChangeZone | Origin$ Command | Destination$ Exile | Defined$ Self
T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | CheckSVar$ Total | SVarCompare$ GE2 | Execute$ Choose | TriggerZones$ Battlefield
SVar:Choose:DB$ ChooseCard | ChoiceZone$ Exile | AtRandom$ True | Choices$ Card.ExiledWithSource | SubAbility$ Offer
SVar:Offer:DB$ Play | Defined$ ChosenCard | ValidSA$ Spell | WithoutManaCost$ True | Optional$ True | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearChosenCard$ True
SVar:Total:ExiledWith$Amount
Oracle:Text.";
const ONE: &str = "Name:Test Orchard
ManaCost:0
Types:Sorcery
A:SP$ GainLife | LifeAmount$ 2
Oracle:Text.";
const TWO: &str = "Name:Test Grove
ManaCost:0
Types:Instant
A:SP$ GainLife | LifeAmount$ 3
Oracle:Text.";
const SNARE: &str = "Name:Test Autumn Snare
ManaCost:0
Types:Instant
A:SP$ Destroy | ValidTgts$ Creature
Oracle:Text.";
const DEVICE: &str = "Name:Test Archive Gate
ManaCost:3
Types:Artifact
A:AB$ Counter | Cost$ 0 | ValidTgts$ Card | TargetType$ Spell
Oracle:Text.";
const FOX: &str = "Name:Test Archive Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/1\nOracle:";
const OTHER: &str = "Name:Test Late Return
ManaCost:0
Types:Instant
A:SP$ GainLife | LifeAmount$ 1
S:Mode$ Continuous | Affected$ Card.Self | AffectedZone$ Exile | EffectZone$ Exile | MayPlay$ True
Oracle:Text.";

fn scene(n: u32) -> (Scenario, ObjectId) {
    let host = HOST.replace("GE2", &format!("GE{n}"));
    assert_eq!(forge_test_blockers(&host), Vec::<String>::new());
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[&host, ONE, TWO, SNARE, DEVICE, FOX, OTHER], &[]),
        2234,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    let source = sc.card(A, Battlefield, NAME);
    (sc, source)
}
fn upkeep(s: &mut Script) {
    for _ in 0..90 {
        if s.st.turn.active == A && s.st.turn.step == Step::Upkeep {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            k => panic!("unexpected {k:?}"),
        };
    }
    panic!("did not reach upkeep")
}
fn two_spells() -> Script {
    let (mut sc, source) = scene(2);
    sc.card(A, Hand, "Test Orchard");
    sc.card(B, Hand, "Test Grove");
    sc.card(A, Exile, "Test Late Return");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("as it resolves") && text.contains("at random"),
        "{text}"
    );
    s.cast("Test Orchard");
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.player(A).life, 40);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 42);
    assert!(s.find(A, Exile, "Test Orchard").is_some());
    s.pass().cast("Test Grove").pass_all().pass_all();
    assert_eq!(s.st.player(B).life, 43);
    assert!(s.find(B, Exile, "Test Grove").is_some());
    s
}

#[test]
fn cr_607_2a_seeded_choice_samples_only_this_link_and_replays_before_and_after() {
    let mut s = two_spells();
    upkeep(&mut s);
    assert_eq!(s.st.stack.len(), 1);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    s.pass_all();
    saved.pass_all();
    assert_eq!(s.options(), saved.options());
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
    let [OptionDesc::Card { card }] = s.options() else {
        panic!("one random card")
    };
    let name = s.name(*card);
    let gain = match name.as_str() {
        "Test Grove" => 3,
        "Test Orchard" => 2,
        n => panic!("unexpected {n}"),
    };
    let mut chosen = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved, &mut chosen] {
        g.respond(Response::Pick(vec![0]));
        assert_eq!(g.st.stack.len(), 1);
        g.pass_all();
        assert_eq!(g.st.player(A).life, 42 + gain);
        assert_eq!(g.st.zones.exile.len(), 2);
        g.pass_all();
        upkeep(g);
        assert!(g.st.stack.is_empty());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
    assert_eq!(s.st.state_hash(), chosen.st.state_hash());
}

#[test]
fn cr_603_4_the_count_is_rechecked_and_new_objects_do_not_inherit_links() {
    for after in [false, true] {
        let mut s = two_spells();
        if after {
            upkeep(&mut s);
            assert_eq!(s.st.stack.len(), 1);
        }
        let old = s.find(A, Exile, "Test Orchard").unwrap();
        let moved = move_object(&mut s.st, old, Graveyard, LibraryPosition::Top, None);
        move_object(&mut s.st, moved, Exile, LibraryPosition::Top, None);
        if !after {
            upkeep(&mut s);
        } else {
            s.pass_all();
        }
        assert!(s.st.stack.is_empty());
        assert_eq!(s.kind(), ChoiceKind::Priority);
    }
}

#[test]
fn declining_leaves_the_chosen_card_for_later_upkeeps() {
    let mut s = two_spells();
    for _ in 0..2 {
        upkeep(&mut s);
        s.pass_all();
        assert!(matches!(s.kind(), ChoiceKind::PlayNow { .. }));
        s.respond(Response::Pick(vec![]));
        assert_eq!(s.st.zones.exile.len(), 3);
        assert!(!s.can_cast("Test Grove"));
        s.pass_all();
    }
}

#[test]
fn cr_608_2b_countered_spells_illegal_targets_and_other_origins_are_excluded() {
    for counter in [false, true] {
        let (mut sc, _) = scene(1);
        sc.card(A, Hand, "Test Autumn Snare");
        sc.card(A, Battlefield, "Test Archive Gate");
        let fox = sc.card(A, Battlefield, "Test Archive Fox");
        sc.card(A, Exile, "Test Late Return");
        let mut s = Script::new(sc.build());
        s.cast("Test Late Return");
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert!(s.find(A, Graveyard, "Test Late Return").is_some());
        s.cast("Test Autumn Snare").target_object(fox).pass_all();
        if counter {
            let spell = s.st.stack[0].id;
            s.activate("Test Archive Gate")
                .target_object(spell)
                .pass_all();
        } else {
            move_object(&mut s.st, fox, Graveyard, LibraryPosition::Top, None);
            s.pass_all();
        }
        assert!(s.find(A, Graveyard, "Test Autumn Snare").is_some());
        upkeep(&mut s);
        assert!(s.st.stack.is_empty());
    }
}

#[test]
fn cr_616_1_two_sources_cannot_link_the_same_card() {
    for choose in [0, 1] {
        let (mut sc, _) = scene(1);
        sc.card(A, Battlefield, NAME);
        sc.card(A, Hand, "Test Orchard");
        let mut s = Script::new(sc.build());
        s.cast("Test Orchard");
        if s.kind() == ChoiceKind::OrderTriggers {
            s.respond(Response::Order(vec![0, 1]));
        }
        s.pass_all().pass_all().pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
        assert_eq!(s.options().len(), 2);
        let OptionDesc::Lasting { id, .. } = s.options()[choose] else {
            panic!("one resolution effect")
        };
        let winner = s.st.lasting.iter().find(|e| e.id == id).unwrap().source;
        s.respond(Response::Pick(vec![choose]));
        upkeep(&mut s);
        assert_eq!(s.st.stack.len(), 1);
        assert!(matches!(s.st.stack[0].kind,StackKind::Ability{source,..}if source==winner));
        s.pass_all();
        assert!(matches!(s.kind(), ChoiceKind::PlayNow { .. }));
    }
}

#[test]
fn reject_other_filters_durations_thresholds_and_cast_terms() {
    for bad in [
        HOST.replace("Fizzle$ False", "Fizzle$ True"),
        HOST.replace(
            "ExiledWithEffectSource$ True",
            "ExiledWithEffectSource$ False",
        ),
        HOST.replace("GE2", "LE2"),
        HOST.replace("ExiledWith$Amount", "Count$Valid Creature"),
        HOST.replace("AtRandom$ True", "AtRandom$ False"),
        HOST.replace("WithoutManaCost$ True", "WithoutManaCost$ False"),
        HOST.replace("ClearChosenCard$ True", "ClearChosenCard$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn sample_before_checking_for_a_legal_target_and_never_reroll() {
    let mut offers = 0;
    for snare_first in [true, false] {
        let (mut sc, _) = scene(2);
        sc.cards(A, Hand, &["Test Orchard", "Test Autumn Snare"]);
        let fox = sc.card(A, Battlefield, "Test Archive Fox");
        let mut s = Script::new(sc.build());
        if !snare_first {
            s.cast("Test Orchard").pass_all().pass_all();
        }
        s.cast("Test Autumn Snare")
            .target_object(fox)
            .pass_all()
            .pass_all();
        if snare_first {
            s.cast("Test Orchard").pass_all().pass_all();
        }
        assert_eq!(s.st.zones.exile.len(), 2);
        upkeep(&mut s);
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        if matches!(s.kind(), ChoiceKind::PlayNow { .. }) {
            offers += 1;
            let [OptionDesc::Card { card }] = s.options() else {
                panic!("one card")
            };
            assert_eq!(s.name(*card), "Test Orchard");
        } else {
            assert_eq!(s.kind(), ChoiceKind::Priority);
        }
    }
    // The same seed and reverse order put the uncastable card
    // at the sampled position in exactly one of the two games.
    assert_eq!(offers, 1);
}

#[test]
fn the_upkeep_trigger_retains_its_source_after_departure() {
    let (mut sc, source) = scene(1);
    sc.card(A, Hand, "Test Orchard");
    let mut s = Script::new(sc.build());
    s.cast("Test Orchard").pass_all().pass_all();
    upkeep(&mut s);
    assert_eq!(s.st.stack.len(), 1);
    move_object(&mut s.st, source, Graveyard, LibraryPosition::Top, None);
    s.pass_all();
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
    s.respond(Response::Pick(vec![0])).pass_all();
    assert_eq!(s.st.player(A).life, 44);
}
