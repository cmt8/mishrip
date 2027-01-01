//! D-2273. One optional placement between the exile loop and the spell offer.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Quarry Guide";
const GUIDE:&str="Name:Test Quarry Guide
ManaCost:2
Types:Creature Scout
PT:2/2
R:Event$ Cascade | ActiveZones$ Battlefield | ValidPlayer$ You | ReplaceWith$ Find | ReplacementResult$ Updated | Description$ Text.
SVar:Find:DB$ ChangeZone | Origin$ Exile | Destination$ Battlefield | ChangeNum$ 1 | ChooseFromDefined$ ReplacedCards.Land | Hidden$ True | Tapped$ True
Oracle:As you cascade, you may put a land card onto the battlefield tapped.";
const RUSH: &str = "Name:Test Quarry Rush\nManaCost:3\nTypes:Instant\nK:Cascade\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Cascade";
const GIFT: &str = "Name:Test Quarry Gift\nManaCost:2\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const CAMP: &str = "Name:Test Quarry Camp\nManaCost:no cost\nTypes:Land\nT:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Gain | TriggerDescription$ Text.\nSVar:Gain:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";
const KILL: &str = "Name:Test Quarry End\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const WAY: &str = "Name:Test Quarry Road\nManaCost:0\nTypes:Instant\nA:SP$ Discover | Num$ 3 | SpellDescription$ Text.\nOracle:Discover 3.";
const SHOCK: &str = "Name:Test Shockland\nManaCost:no cost\nTypes:Land Island Swamp\n\
    R:Event$ Moved | ValidCard$ Card.Self | Destination$ Battlefield | ReplaceWith$ DBTap | ReplacementResult$ Updated | Description$ Text.\n\
    SVar:DBTap:DB$ Tap | ETB$ True | Defined$ Self | UnlessCost$ PayLife<2> | UnlessPayer$ You\n\
    Oracle:Text.";

fn scene(active: PlayerId) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GUIDE, RUSH, GIFT, CAMP, KILL, WAY, SHOCK], &[]),
        2273,
    );
    sc.turn(active, Step::PrecombatMain);
    sc.cards(A, Battlefield, &["Forest"; 3]);
    sc.library(B, "Forest", 8);
    sc.cards(
        A,
        Hand,
        &["Test Quarry Rush", "Test Quarry Road", "Test Quarry End"],
    );
    sc
}
fn cascade(s: &mut Script) {
    if s.who() == B {
        s.pass();
    }
    s.cast("Test Quarry Rush").pay().pass_all();
}
fn land_offer(s: &Script, n: usize) {
    assert_eq!(
        s.kind(),
        ChoiceKind::ChooseFrom {
            owner: A,
            zone: Exile
        }
    );
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
    assert_eq!(s.options().len(), n);
}
fn spell_offer(s: &Script) {
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
    let [OptionDesc::Card { card }] = s.options() else {
        panic!("unexpected cast options")
    };
    assert_eq!(s.name(*card), "Test Quarry Gift");
}

#[test]
fn cr_702_85b_finish_exiling_then_offer_a_land_before_the_spell_and_wait_for_triggers() {
    for decline in [true, false] {
        let mut sc = scene(A);
        let guide = sc.card(A, Battlefield, NAME);
        let old = sc.card(A, Exile, "Swamp");
        let left = sc.card(A, Library, "Forest");
        sc.cards(
            A,
            Library,
            &[
                "Test Quarry Gift",
                "Mountain",
                "Test Quarry Rush",
                "Test Quarry Camp",
            ],
        );
        sc.st.players[A.index()].lands_played_this_turn = 1;
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(guide)).join(" ");
        assert!(
            text.contains("As you cascade") && text.contains("tapped"),
            "{text}"
        );
        cascade(&mut s);
        land_offer(&s, 2);
        assert_eq!(s.st.zones.list(Library, A), &[left]);
        assert!(!s.options().contains(&OptionDesc::Card { card: old }));
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            g.pick(
                "land",
                |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)=="Test Quarry Camp"),
            );
            let camp = g.find(A, Battlefield, "Test Quarry Camp").unwrap();
            assert!(g.st.object(camp).tapped);
            assert_eq!(g.st.player(A).lands_played_this_turn, 1);
            spell_offer(g);
            assert_eq!(g.st.player(A).life, 40);
            g.respond(Response::Pick(if decline { vec![] } else { vec![0] }));
            assert_eq!(g.st.zones.exile, [old]);
            assert_eq!(g.find(A, Battlefield, "Test Quarry Camp"), Some(camp));
            assert_eq!(
                g.st.zones.list(Library, A).len(),
                if decline { 4 } else { 3 }
            );
            assert_eq!(g.st.zones.list(Library, A).last(), Some(&left));
            assert_eq!(g.st.stack.len(), if decline { 2 } else { 3 });
            g.pass_all();
            assert_eq!(g.st.player(A).life, 42);
            if !decline {
                g.pass_all();
                assert_eq!(g.st.player(A).life, 45);
            }
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}
#[test]
fn cr_305_4_two_instances_use_distinct_lands_even_on_another_turn_with_no_hit() {
    let mut sc = scene(B);
    sc.cards(A, Battlefield, &[NAME, NAME]);
    sc.cards(A, Library, &["Test Quarry Rush", "Mountain", "Plains"]);
    let mut s = Script::new(sc.build());
    cascade(&mut s);
    land_offer(&s, 2);
    s.respond(Response::Pick(vec![0]));
    land_offer(&s, 1);
    s.respond(Response::Pick(vec![0]));
    assert_eq!(s.kind(), ChoiceKind::Priority);
    for name in ["Plains", "Mountain"] {
        assert!(s.st.object(s.find(A, Battlefield, name).unwrap()).tapped);
    }
    assert_eq!(s.st.player(A).lands_played_this_turn, 0);
    assert!(s.st.zones.exile.is_empty());
    assert_eq!(s.st.zones.list(Library, A).len(), 1);
    assert_eq!(
        s.count(|e| matches!(e, Event::CastWhileResolving { .. })),
        0
    );
}
#[test]
fn cr_614_12_a_replacement_choice_preserves_the_tapped_instruction_and_pending_cast() {
    let mut sc = scene(A);
    sc.card(A, Battlefield, NAME);
    sc.cards(A, Library, &["Test Quarry Gift", "Test Shockland"]);
    let mut s = Script::new(sc.build());
    cascade(&mut s);
    land_offer(&s, 1);
    s.respond(Response::Pick(vec![0]));
    assert_eq!(s.options(), [OptionDesc::Accept, OptionDesc::Decline]);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pick("pay life", |_, o| *o == OptionDesc::Accept);
    assert_eq!(s.st.player(A).life, 38);
    assert!(
        s.st.object(s.find(A, Battlefield, "Test Shockland").unwrap())
            .tapped
    );
    spell_offer(&s);
}
#[test]
fn cr_702_85b_a_decline_leaves_the_land_for_random_return() {
    let mut sc = scene(A);
    sc.card(A, Battlefield, NAME);
    sc.cards(A, Library, &["Test Quarry Gift", "Plains"]);
    let mut s = Script::new(sc.build());
    cascade(&mut s);
    land_offer(&s, 1);
    s.respond(Response::Pick(vec![]));
    spell_offer(&s);
    s.respond(Response::Pick(vec![0]));
    assert!(s.find(A, Library, "Plains").is_some());
    assert!(s.find(A, Battlefield, "Plains").is_none());
}
#[test]
fn cr_611_3_only_a_live_rule_for_this_controller_and_this_cascade() {
    for case in ["opponent", "removed", "discover"] {
        let mut sc = scene(A);
        sc.card(if case == "opponent" { B } else { A }, Battlefield, NAME);
        sc.cards(A, Library, &["Test Quarry Gift", "Island"]);
        let mut s = Script::new(sc.build());
        match case {
            "opponent" => cascade(&mut s),
            "removed" => {
                s.cast("Test Quarry Rush")
                    .pay()
                    .cast("Test Quarry End")
                    .target(NAME)
                    .pay()
                    .pass_all()
                    .pass_all();
            }
            _ => {
                s.cast("Test Quarry Road").pass_all();
            }
        }
        spell_offer(&s);
    }
}
#[test]
fn reject_mandatory_placements_other_groups_and_skipping_the_original_action() {
    for (from, to) in [
        ("you may put", "put"),
        ("ReplacedCards.Land", "ReplacedCards"),
        ("ChangeNum$ 1", "ChangeNum$ 2"),
        ("Tapped$ True", "Tapped$ False"),
        ("ValidPlayer$ You", "ValidPlayer$ Opponent"),
        ("ActiveZones$ Battlefield", "ActiveZones$ Command"),
        ("Updated", "Replaced"),
        ("Origin$ Exile", "Origin$ Graveyard"),
        ("Hidden$ True", "Hidden$ True | Mandatory$ True"),
    ] {
        assert!(
            !forge_test_blockers(&GUIDE.replace(from, to)).is_empty(),
            "{to}"
        );
    }
}
