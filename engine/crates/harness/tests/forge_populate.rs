//! D-230. Populate chooses a creature token at resolution.
//! See docs/rules-notes/d230-populate.md.

use card_model::{CounterKind, Keyword};
use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, step,
};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const TOKENS: [(&str, &str); 3] = [
    (
        "test_lark",
        "Name:Test Sky Bird\nManaCost:no cost\nTypes:Creature Bird\nColors:blue\nPT:1/1\nK:Flying\nOracle:Flying",
    ),
    (
        "test_cat",
        "Name:Test Hidden Cat\nManaCost:no cost\nTypes:Creature Cat\nColors:green\nPT:3/4\nK:Shroud\nOracle:Shroud",
    ),
    (
        "test_mirror",
        "Name:Test Shard\nManaCost:no cost\nTypes:Artifact\nOracle:",
    ),
];
const CAST: &str = "Name:Test Village\nManaCost:0\nTypes:Instant\n\
    A:SP$ CopyPermanent | Populate$ True | SpellDescription$ Text.\nOracle:Populate.";
const MAKE_BIRD: &str = "Name:Test Nest\nManaCost:0\nTypes:Instant\n\
    A:SP$ Token | TokenScript$ test_lark | SpellDescription$ Text.\nOracle:Text.";
const MAKE_CAT: &str = "Name:Test Litter\nManaCost:0\nTypes:Instant\n\
    A:SP$ Token | TokenScript$ test_cat | SpellDescription$ Text.\nOracle:Text.";
const MAKE_GLASS: &str = "Name:Test Glass\nManaCost:0\nTypes:Instant\n\
    A:SP$ Token | TokenScript$ test_mirror | SpellDescription$ Text.\nOracle:Text.";
const PERSON: &str = "Name:Test Potter\nManaCost:0\nTypes:Creature Human\nPT:2/3\nOracle:";

fn scene(populate: &str, extra: &[&str]) -> Scenario {
    let mut scripts = vec![populate, MAKE_BIRD, MAKE_CAT, MAKE_GLASS, PERSON];
    scripts.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&scripts, &TOKENS),
        230,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 12);
        sc.cards(p, Zone::Hand, &["Test Nest", "Test Litter", "Test Glass"]);
    }
    sc.card(A, Zone::Hand, "Test Village");
    sc
}

fn tokens(s: &Script, player: PlayerId) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|o| s.st.object(*o).is_token && chars(&s.st, *o).controller == player)
        .collect()
}

fn advance(s: &mut Script, until: impl Fn(&Script) -> bool) {
    for _ in 0..150 {
        if until(s) {
            return;
        }
        if s.kind() == ChoiceKind::Priority {
            s.pass();
            continue;
        }
        let r = match &s.decision().prim {
            Primitive::PickN { min, .. } => Response::Pick((0..*min).collect()),
            Primitive::PickNumber { min, .. } => Response::Number(*min),
            Primitive::Allocate { per_min, .. } => Response::Allocate(per_min.clone()),
            Primitive::Order => Response::Order((0..s.options().len()).collect()),
        };
        s.respond(r);
    }
    panic!("did not reach requested step");
}

#[test]
fn no_matching_token_skips_the_copy_and_continues() {
    let cast = CAST
        .replace("Populate$ True", "Populate$ True | SubAbility$ Life")
        .replace(
            "Oracle:Populate.",
            "SVar:Life:DB$ GainLife | Defined$ You | LifeAmount$ 2\nOracle:Text.",
        );
    let mut sc = scene(&cast, &[]);
    sc.card(A, Zone::Battlefield, "Test Potter");
    let mut s = Script::new(sc.build());
    s.cast("Test Glass").pass_all();
    s.pass().cast("Test Litter").pass_all();
    let before = s.st.player(A).life;
    s.cast("Test Village").pass_all();
    assert_eq!(s.st.player(A).life, before + 2);
    assert_eq!(tokens(&s, A).len(), 1);
    assert_eq!(tokens(&s, B).len(), 1);
}

#[test]
fn choose_a_shrouded_token_or_a_token_just_created_by_this_spell() {
    let first = MAKE_BIRD
        .replace("Test Nest", "Test Village")
        .replace("test_lark |", "test_lark | SubAbility$ Village |")
        .replace(
            "Oracle:Text.",
            "SVar:Village:DB$ CopyPermanent | Populate$ True\nOracle:Text.",
        );
    let sc = scene(&first, &[]);
    let mut s = Script::new(sc.build());
    s.cast("Test Litter").pass_all();
    s.cast("Test Glass").pass_all();
    s.pass().cast("Test Nest").pass_all();
    s.cast("Test Village").pass_all();
    assert_eq!(s.kind(), ChoiceKind::Populate);
    let offered: Vec<_> = s
        .options()
        .iter()
        .map(|o| match *o {
            OptionDesc::Card { card } => s.name(card),
            ref other => panic!("unexpected option {other:?}"),
        })
        .collect();
    assert_eq!(offered, ["Test Hidden Cat", "Test Sky Bird"]);
    let mut load = load_json(&save_json(&s.st)).unwrap();
    let before = load.state_hash();
    for invalid in [vec![], vec![2], vec![0, 1]] {
        assert!(step(&mut load, Response::Pick(invalid)).is_err());
        assert_eq!(load.state_hash(), before);
    }
    let answer = Response::Pick(vec![0]);
    step(&mut load, answer.clone()).unwrap();
    s.respond(answer);
    assert_eq!(s.st.state_hash(), load.state_hash());
    let copies = tokens(&s, A);
    assert_eq!(copies.len(), 4);
    assert_eq!(s.name(copies[3]), "Test Hidden Cat");
    assert!(chars(&s.st, copies[3]).has(Keyword::Shroud));
    assert_eq!(tokens(&s, B).len(), 1);
}

#[test]
fn a_doubled_populate_tracks_both_new_tokens_and_never_copies_counters() {
    let delayed = CAST.replace(
        "Populate$ True",
        "Populate$ True | PumpKeywords$ Haste | AtEOT$ Sacrifice",
    );
    let double = "Name:Test Omen\nManaCost:0\nTypes:Enchantment\n\
        R:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | ReplaceWith$ Scale | Description$ Text.\n\
        SVar:Scale:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
    let mut sc = scene(&delayed, &[double]);
    sc.card(A, Zone::Hand, "Test Omen");
    let mut s = Script::new(sc.build());
    s.cast("Test Nest").pass_all();
    let original = tokens(&s, A)[0];
    engine_core::actions::execute(
        &mut s.st,
        engine_core::actions::GameAction::PutCounters {
            object: original,
            kind: CounterKind::PlusOne,
            n: 5,
        },
    );
    s.cast("Test Omen").pass_all();
    s.cast("Test Village").pass_all();
    let ids = tokens(&s, A);
    assert_eq!(ids.len(), 3);
    assert_eq!(chars(&s.st, original).power, Some(6));
    for &copy in &ids[1..] {
        assert_eq!(chars(&s.st, copy).power, Some(1));
        assert!(chars(&s.st, copy).has(Keyword::Haste));
    }
    advance(&mut s, |s| s.st.turn.active == B);
    assert_eq!(tokens(&s, A), [original]);
}

#[test]
fn a_populated_token_can_enter_tapped_and_attacking() {
    let captain = "Name:Test Meadow Captain\nManaCost:0\nTypes:Creature Human\nPT:3/2\n\
        T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Recruit | TriggerDescription$ Text.\n\
        SVar:Recruit:DB$ CopyPermanent | Populate$ True | TokenTapped$ True | TokenAttacking$ True\nOracle:Text.";
    let mut sc = scene(CAST, &[captain]);
    sc.card(A, Zone::Battlefield, "Test Meadow Captain");
    let mut s = Script::new(sc.build());
    s.cast("Test Nest").pass_all();
    advance(&mut s, |s| s.kind() == ChoiceKind::DeclareAttackers);
    s.pick("attack", |_, o| {
        matches!(o, OptionDesc::Attack { defender: B, .. })
    });
    advance(&mut s, |s| s.st.turn.step == Step::DeclareBlockers);
    let ids = tokens(&s, A);
    assert_eq!(ids.len(), 2);
    assert!(!s.st.object(ids[0]).tapped);
    assert!(s.st.object(ids[1]).tapped);
    assert_eq!(s.count(|e| matches!(e, Event::EnteredAttacking { .. })), 1);
    assert_eq!(s.count(|e| matches!(e, Event::AttackerDeclared { .. })), 1);
}

#[test]
fn unsupported_combinations_do_not_imply_an_ordinary_copy() {
    for params in [
        "Populate$ False",
        "Populate$ True | ValidTgts$ Creature",
        "Populate$ True | Defined$ Self",
        "Populate$ True | NumCopies$ 2",
        "Populate$ True | NonLegendary$ True",
        "Populate$ True | Choices$ Creature",
        "Populate$ True | Controller$ Opponent",
    ] {
        let script = CAST.replace("Populate$ True", params);
        assert!(!forge_test_blockers(&script).is_empty(), "{params}");
    }
}
