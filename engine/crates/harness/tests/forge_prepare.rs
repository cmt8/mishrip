//! D-241. Preparation is a public designation and a linked copy in exile.
//! See docs/rules-notes/d241-prepare.md.

use card_model::{Color, Layout, color_identity};
use engine_core::Response;
use engine_core::{ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, player_view};
use engine_core::{layers::chars, testing::Scenario, turn::Step, zones::Zone};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const PROF: &str = "Name:Test Tutor\nManaCost:0\nTypes:Creature Cat Wizard\nPT:2/3\n\
    K:ETBReplacement:Other:Enter\n\
    SVar:Enter:DB$ AlterAttribute | Attributes$ Prepared | SpellDescription$ Text.\n\
    A:AB$ AlterAttribute | Cost$ 0 | Attributes$ Prepared | SpellDescription$ Text.\n\
    AlternateMode:Prepare\nOracle:Text.\n\nALTERNATE\n\n\
    Name:Test Lesson\nManaCost:0\nTypes:Instant\n\
    A:SP$ PutCounter | ValidTgts$ Creature | CounterType$ P1P1 | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Twin\nManaCost:0\nTypes:Instant\n\
    A:SP$ CopyPermanent | ValidTgts$ Creature | AddKeywords$ Haste | SpellDescription$ Text.\nOracle:Text.";
const RETURN: &str = "Name:Test Retreat\nManaCost:0\nTypes:Instant\n\
    A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const STEAL: &str = "Name:Test Borrow\nManaCost:0\nTypes:Instant\n\
    A:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const PHASE: &str = "Name:Test Vanish\nManaCost:0\nTypes:Instant\n\
    A:SP$ Phases | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Cancel\nManaCost:0\nTypes:Instant\n\
    A:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";

fn scene(prof: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[prof, COPY, RETURN, STEAL, STOP, PHASE], &[]),
        241,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.card(A, Zone::Hand, "Test Tutor");
    sc.turn(A, Step::PrecombatMain);
    sc
}

fn can_cast(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::CastSpell{card} if *card==id))
}
fn enter(s: &mut Script) -> (ObjectId, ObjectId) {
    let hand = s.find(A, Zone::Hand, "Test Tutor").unwrap();
    assert!(can_cast(s, hand));
    assert!(!s.has(|_, o| matches!(o,OptionDesc::CastFace{card,..} if *card==hand)));
    s.cast("Test Tutor").pass_all();
    let id = s.find(A, Zone::Battlefield, "Test Tutor").unwrap();
    let copy = s.st.prepared[&id].unwrap();
    assert!(s.st.object(copy).spell_copy);
    assert_eq!(s.st.object(copy).zone, Zone::Exile);
    assert_eq!(s.name(copy), "Test Lesson");
    s.st.check_invariants().unwrap();
    (id, copy)
}

#[test]
fn one_designation_copy_and_pending_announcement_round_trip() {
    let mut s = Script::new(scene(PROF).build());
    let (id, copy) = enter(&mut s);
    s.activate("Test Tutor").pass_all();
    assert_eq!(s.st.zones.exile, [copy]);
    assert_eq!(
        s.events
            .iter()
            .filter(|e| matches!(e, Event::Prepared { .. }))
            .count(),
        1
    );
    for p in [A, B] {
        let v = player_view(&s.st, p);
        assert!(v.battlefield.iter().any(|o| o.id == id && o.prepared));
        assert_eq!(v.exile[0].prepared_by, Some(id));
    }
    assert!(can_cast(&s, copy));
    s.cast("Test Lesson");
    assert!(matches!(s.kind(), ChoiceKind::ChooseTargets { .. }));
    let spell = s.st.stack.last().unwrap().id;
    assert_eq!(s.st.prepared.get(&id), Some(&Some(spell)));
    assert!(s.st.zones.exile.is_empty());
    let json = save_json(&s.st);
    let loaded = load_json(&json).unwrap();
    assert_eq!(s.st.state_hash(), loaded.state_hash());
    s.st = loaded;
    s.target_object(id);
    assert!(s.st.prepared.is_empty());
    assert!(
        s.events
            .iter()
            .any(|e| matches!(e,Event::Unprepared{object} if *object==id))
    );
    assert!(s.st.object(spell).spell_copy);
    s.pass_all();
    assert_eq!(chars(&s.st, id).power, Some(3));
    assert!(s.st.zones.graveyards[A.index()].is_empty());
    assert!(!s.st.objects.contains_key(&spell));
    s.activate("Test Tutor").pass_all();
    let next = s.st.prepared[&id].unwrap();
    assert_ne!(next, copy);
    assert!(can_cast(&s, next));
}

#[test]
fn only_the_current_controller_can_cast_and_countering_does_not_return_the_copy() {
    let mut sc = scene(PROF);
    sc.card(B, Zone::Hand, "Test Borrow");
    sc.card(A, Zone::Hand, "Test Cancel");
    let mut s = Script::new(sc.build());
    let (id, copy) = enter(&mut s);
    s.pass();
    assert!(!can_cast(&s, copy));
    s.cast("Test Borrow").target_object(id).pass_all();
    assert_eq!(s.who(), A);
    assert!(!can_cast(&s, copy));
    s.pass();
    assert!(can_cast(&s, copy));
    s.cast("Test Lesson").target_object(id);
    let spell = s.st.stack.last().unwrap().id;
    assert_eq!(s.st.object(spell).owner, B);
    assert_eq!(s.st.object(spell).controller, B);
    s.pass().cast("Test Cancel").target_object(spell).pass_all();
    assert_eq!(chars(&s.st, id).power, Some(2));
    assert!(!s.st.objects.contains_key(&spell));
    assert!(s.st.prepared.is_empty());
    assert!(s.st.zones.exile.is_empty());
}

#[test]
fn a_departed_source_cannot_reprepare_and_its_old_copy_disappears() {
    let mut sc = scene(PROF);
    sc.card(A, Zone::Hand, "Test Retreat");
    let mut s = Script::new(sc.build());
    let (id, copy) = enter(&mut s);
    s.activate("Test Tutor")
        .cast("Test Retreat")
        .target_object(id)
        .pass_all();
    assert!(!s.st.objects.contains_key(&copy));
    s.pass_all();
    assert!(s.st.prepared.is_empty());
    let (next, new_copy) = enter(&mut s);
    assert_ne!(next, id);
    assert_ne!(new_copy, copy);
}

#[test]
fn phasing_keeps_only_the_designation() {
    let mut sc = scene(PROF);
    sc.card(A, Zone::Hand, "Test Vanish");
    let mut s = Script::new(sc.build());
    let (id, copy) = enter(&mut s);
    s.cast("Test Vanish").target_object(id).pass_all();
    assert_eq!(s.st.prepared[&id], None);
    assert!(!s.st.objects.contains_key(&copy));
    s.st.check_invariants().unwrap();
    for _ in 0..100 {
        if s.st.object(id).zone == Zone::Battlefield {
            break;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(Vec::new()))
            }
            other => panic!("unexpected {other:?}"),
        };
    }
    let next = s.st.prepared[&id].unwrap();
    assert_ne!(next, copy);
    assert_eq!(s.st.zones.exile, [next]);
    assert!(engine_core::players::may_play_face(&s.st, A, next, 0));
    s.st.check_invariants().unwrap();
}

#[test]
fn token_copy_has_its_own_entry_and_exceptions_do_not_reach_the_spell() {
    let mut sc = scene(PROF);
    sc.card(A, Zone::Hand, "Test Twin");
    let mut s = Script::new(sc.build());
    let (id, copy) = enter(&mut s);
    s.cast("Test Twin").target_object(id).pass_all();
    let token =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .find(|o| s.st.object(*o).is_token)
            .unwrap();
    let other = s.st.prepared[&token].unwrap();
    assert_ne!(copy, other);
    assert!(
        chars(&s.st, token)
            .keywords
            .contains(&card_model::Keyword::Haste)
    );
    assert!(
        !chars(&s.st, other)
            .keywords
            .contains(&card_model::Keyword::Haste)
    );
    assert_eq!(s.name(other), "Test Lesson");
    s.pick(
        "token's spell",
        |_, o| matches!(o,OptionDesc::CastSpell{card} if *card==other),
    )
    .target_object(id)
    .pass_all();
    assert_eq!(s.st.prepared.len(), 1);
    assert_eq!(s.st.prepared[&id], Some(copy));
}

#[test]
fn a_referenced_inset_is_compiled_normally_in_either_file_order() {
    let (front, inset) = PROF.split_once("Name:Test Lesson").unwrap();
    let prof = format!("{front}CopyFaceFrom:Test Lesson");
    let lesson = format!(
        "Name:Test Lesson{}",
        inset
            .replace("ManaCost:0", "ManaCost:G")
            .replace("Instant", "Sorcery")
    );
    for scripts in [
        [prof.as_str(), lesson.as_str()],
        [lesson.as_str(), prof.as_str()],
    ] {
        let cat = forge_test_catalog(&scripts, &[]);
        let card = cat.find("Test Tutor").unwrap();
        assert_eq!(cat.get(card).layout, Layout::Prepare);
        assert_eq!(color_identity(cat.get(card)), vec![Color::Green]);
        let mut sc = Scenario::new(GameConfig::commander(2), cat, 241);
        sc.card(A, Zone::Hand, "Test Tutor");
        sc.card(A, Zone::Battlefield, "Forest");
        sc.turn(A, Step::PrecombatMain);
        let mut s = Script::new(sc.build());
        let (id, copy) = enter(&mut s);
        assert!(can_cast(&s, copy));
        s.activate("Test Tutor");
        assert!(!can_cast(&s, copy), "sorcery timing");
        s.pass_all()
            .cast("Test Lesson")
            .target_object(id)
            .pay()
            .pass_all();
        assert_eq!(chars(&s.st, id).power, Some(3));
    }
}

#[test]
fn unknown_insets_or_actions_do_not_fall_back_to_preparation() {
    let front = PROF.split_once("Name:Test Lesson").unwrap().0;
    for s in [
        PROF.replace(
            "Attributes$ Prepared",
            "Attributes$ Prepared | Action$ Remove",
        ),
        PROF.replace("Cost$ 0", "Cost$ 0 | Defined$ Targeted"),
        format!("{front}CopyFaceFrom:Missing"),
    ] {
        assert!(!forge_test_blockers(&s).is_empty(), "{s}");
    }
}

#[test]
fn sacrificing_the_prepared_source_to_cast_its_spell_does_not_erase_the_spell() {
    let (base, _) = PROF.split_once("A:SP$ PutCounter").unwrap();
    let prof = format!(
        "{base}A:SP$ GainLife | Cost$ 0 Sac<1/Creature> | Defined$ You | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text."
    );
    let mut s = Script::new(scene(&prof).build());
    let (id, _) = enter(&mut s);
    let before = s.st.player(A).life;
    s.cast("Test Lesson");
    if s.kind() == ChoiceKind::Sacrifice {
        s.respond(Response::Pick(vec![0]));
    }
    assert!(!s.st.objects.contains_key(&id));
    assert!(s.st.prepared.is_empty());
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(A).life, before + 2);
    assert_eq!(s.st.zones.graveyards[A.index()].len(), 1);
    s.st.check_invariants().unwrap();
}

#[test]
fn a_mixed_or_ambiguous_reference_fails_closed() {
    let (front, inset) = PROF.split_once("Name:Test Lesson").unwrap();
    let prof = format!("{front}CopyFaceFrom:Test Lesson");
    let lesson = format!("Name:Test Lesson{inset}");
    for mut scripts in [
        vec![("prof".to_owned(), format!("{prof}\nK:Flying"))],
        vec![
            ("prof".to_owned(), prof.clone()),
            ("duplicate".to_owned(), lesson.clone()),
        ],
    ] {
        scripts.push(("lesson".to_owned(), lesson.clone()));
        let lib = card_db::forge::Library::build(&scripts, &[], None);
        assert!(!lib.compiles("Test Tutor"));
    }
}

// D-254. The designation can be affected independently of abilities.
#[test]
fn targeting_a_creature_without_an_inset_is_legal_and_unpreparing_expires_only_the_linked_copy() {
    let grant = "Name:Test Campus\nManaCost:0\nTypes:Artifact\n\
        A:AB$ AlterAttribute | Cost$ 0 | ValidTgts$ Creature | Attributes$ Prepared | SpellDescription$ Text.\nOracle:Text.";
    let erase = "Name:Test Eraser\nManaCost:0\nTypes:Artifact\n\
        A:AB$ AlterAttribute | Cost$ 0 | ValidTgts$ Creature | Attributes$ Prepared | Activate$ False | SpellDescription$ Text.\nOracle:Text.";
    let plain = "Name:Test Pupil\nManaCost:0\nTypes:Creature Human\nPT:1/2\nOracle:";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[PROF, grant, erase, plain], &[]),
        254,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Zone::Battlefield, "Test Campus");
    sc.card(A, Zone::Battlefield, "Test Eraser");
    let pupil = sc.card(B, Zone::Battlefield, "Test Pupil");
    let tutor = sc.card(B, Zone::Battlefield, "Test Tutor");
    let mut s = Script::new(sc.build());
    s.activate("Test Campus").target_object(pupil).pass_all();
    assert!(s.st.prepared.is_empty());
    s.activate("Test Campus").target_object(tutor).pass_all();
    let copy = s.st.prepared[&tutor].unwrap();
    assert_eq!(s.st.object(copy).owner, B);
    assert!(!can_cast(&s, copy));
    s.activate("Test Eraser").target_object(tutor).pass_all();
    assert!(s.st.prepared.is_empty());
    assert!(!s.st.objects.contains_key(&copy));
    assert!(
        s.events
            .iter()
            .any(|e| matches!(e,Event::Unprepared{object} if *object==tutor))
    );
    s.activate("Test Campus").target_object(tutor).pass_all();
    assert_ne!(s.st.prepared[&tutor], Some(copy));
    s.st.check_invariants().unwrap();
}

#[test]
fn unprepared_upkeep_condition_prevents_a_second_trigger() {
    let tut=PROF.replace("K:ETBReplacement:Other:Enter",
        "T:Mode$ Phase | Phase$ Upkeep | CheckSVar$ Count$ValidSelf Card.!IsPrepared | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Enter | TriggerDescription$ Text.");
    for already in [false, true] {
        let mut sc = scene(&tut);
        let id = sc.card(A, Zone::Battlefield, "Test Tutor");
        sc.turn(B, Step::End);
        let mut s = Script::new(sc.build());
        if already {
            s.pass().activate("Test Tutor").pass_all();
        }
        for _ in 0..24 {
            if s.st.turn.active == A && s.st.turn.step == Step::Upkeep {
                break;
            }
            s.pass();
        }
        assert_eq!(s.st.turn.step, Step::Upkeep);
        assert_eq!(s.st.stack.len(), usize::from(!already));
        if !already {
            s.pass_all();
        }
        assert!(s.st.prepared[&id].is_some());
        assert_eq!(s.st.zones.exile.len(), 1);
    }
}

#[test]
fn replacement_form_gives_the_same_entry_as_a_keyword() {
    let tut=PROF.replace("K:ETBReplacement:Other:Enter",
        "R:Event$ Moved | ValidCard$ Card.Self | Destination$ Battlefield | ReplacementResult$ Updated | ReplaceWith$ Enter | Description$ Text.");
    let mut s = Script::new(scene(&tut).build());
    let (_, copy) = enter(&mut s);
    assert!(can_cast(&s, copy));
    assert!(s.st.stack.is_empty());
}

#[test]
fn repeated_layout_metadata_must_agree() {
    let repeated = PROF.replace(
        "AlternateMode:Prepare",
        "AlternateMode:Prepare\nAlternateMode:Prepare",
    );
    let cat = forge_test_catalog(&[&repeated], &[]);
    assert_eq!(
        cat.get(cat.find("Test Tutor").unwrap()).layout,
        Layout::Prepare
    );
    for conflict in ["Meld", "DoubleFaced"] {
        let different = PROF.replace(
            "AlternateMode:Prepare",
            &format!("AlternateMode:{conflict}\nAlternateMode:Prepare"),
        );
        assert!(!forge_test_blockers(&different).is_empty());
    }
}
