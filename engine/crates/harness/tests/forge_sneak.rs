//! D-1253. CR 702.190. Invented spells, including a permanent spell copy.
mod knowledge;
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response,
    client::{EventView, Seat},
    events::DamageTarget,
    seat_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{
    forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script, text::board,
};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const FOX: &str = "Name:Test Creek Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/1\nOracle:";
const LYNX: &str = "Name:Test Creek Lynx\nManaCost:3 G\nTypes:Creature Cat\nPT:3/2\nK:Sneak:G\n\
 T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Gain | TriggerDescription$ Text.\n\
 SVar:Gain:DB$ GainLife | LifeAmount$ 2\nOracle:Sneak {G}\\nText.";
const SURPRISE: &str = "Name:Test Creek Surprise\nManaCost:3 G\nTypes:Sorcery\nK:Sneak:G\nA:SP$ GainLife | LifeAmount$ 3\nOracle:Sneak {G}\\nText.";
const WARDEN: &str = "Name:Test Creek Warden\nManaCost:3\nTypes:Legendary Planeswalker Jace\nLoyalty:4\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1\nOracle:Text.";
const COPY: &str = "Name:Test Creek Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Creature.YouCtrl | TargetType$ Spell\nOracle:Copy target creature spell you control.";
const CUT: &str = "Name:Test Creek Cut\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent\nOracle:Text.";
const STOP: &str = "Name:Test Creek Lock\nManaCost:1\nTypes:Artifact\nS:Mode$ CantBeCast | ValidCard$ Card.nonCreature | Caster$ Player | Description$ Text.\nOracle:Text.";
const BELL: &str = "Name:Test Creek Bell\nManaCost:4\nTypes:Artifact\nK:Sneak:G\nOracle:Sneak {G}";
const SCOUT: &str = "Test Creek Fox";
const CAT: &str = "Test Creek Lynx";
const SPELL: &str = "Test Creek Surprise";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[FOX, LYNX, SURPRISE, WARDEN, COPY, CUT, STOP, BELL], &[]),
        1253,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Forest", 7);
    }
    sc.cards(
        A,
        Hand,
        &[
            CAT,
            SPELL,
            "Test Creek Cut",
            "Test Creek Echo",
            "Test Creek Bell",
        ],
    );
    sc
}
fn attack(s: &mut Script, id: ObjectId, p: PlayerId) {
    s.pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker: id,
            defender: p,
        }
    });
}
fn pay(s: &mut Script, name: &str, id: ObjectId) {
    assert!(!s.can_cast(name));
    s.cast_with(name).pay();
    assert_eq!(s.kind(), ChoiceKind::ReturnToHand);
    s.pick("return", |_, o| *o == OptionDesc::Card { card: id });
    assert!(s.find(A, Hand, SCOUT).is_some());
}

#[test]
fn cr_702_190a_instant_timing_only_after_the_blocking_declaration_and_before_damage() {
    for cast in [false, true] {
        let mut sc = scene();
        let id = sc.card(A, Battlefield, SCOUT);
        sc.card(A, Battlefield, "Forest");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(s.find(A, Hand, SPELL).unwrap())).join(" ");
        assert!(
            text.contains("Sneak {G}")
                && text.contains("declare blockers step")
                && text.contains("return an unblocked attacker"),
            "{text}"
        );
        assert!(!s.can_cast_with(SPELL));
        s.pass_all();
        attack(&mut s, id, C);
        assert!(!s.can_cast_with(SPELL));
        s.pass_all();
        assert_eq!(s.st.turn.step, Step::DeclareBlockers);
        assert!(s.can_cast_with(SPELL));
        if cast {
            // The alternative price still works above another spell.
            s.cast("Test Creek Cut").target_object(id);
            pay(&mut s, SPELL, id);
            assert_eq!(s.st.stack.len(), 2);
            s.pass_all();
            assert_eq!(s.st.player(A).life, 43);
            assert!(s.st.combat.as_ref().unwrap().attackers.is_empty());
        } else {
            s.pass_all();
            assert_eq!(s.st.turn.step, Step::CombatDamage);
            assert!(!s.can_cast_with(SPELL));
        }
    }
}

#[test]
fn cr_702_190b_return_fixes_the_defender_and_a_spell_copy_enters_attacking_it() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Forest");
    let first = sc.card(A, Battlefield, SCOUT);
    let second = sc.card(A, Battlefield, SCOUT);
    let st = sc.build();
    let mut observer = EventView::new(&st, Seat::Spectator);
    let mut model = knowledge::Model::new(&st, Seat::Spectator);
    let mut s = Script::new(st);
    s.pass_all();
    attack(&mut s, first, B);
    attack(&mut s, second, C);
    s.pass_all();
    pay(&mut s, CAT, second);
    let spell = s.st.stack[0].id;
    s.cast("Test Creek Echo").target_object(spell).pass_all();
    let view = seat_view(&s.st, Seat::Spectator);
    for e in &s.events {
        model.check(e, &observer.redact(std::slice::from_ref(e)));
    }
    model.check_view(&s.st, &view);
    assert_eq!(view.stack.len(), 2);
    assert!(board(&view).contains("sneak against"));
    assert!(
        view.stack
            .iter()
            .all(|so| so.sneak_defender == Some(DamageTarget::Player(C))
                && so.ninjutsu_defender.is_none())
    );
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mark = s.events.len();
    for g in [&mut s, &mut saved] {
        g.pass_all().pass_all();
        let attackers = &g.st.combat.as_ref().unwrap().attackers;
        assert_eq!(attackers.len(), 3);
        assert!(
            attackers
                .iter()
                .filter(|a| a.attacker != first)
                .all(|a| a.defender == C && g.st.object(a.attacker).tapped)
        );
        assert!(g.st.stack.is_empty());
        assert_eq!(
            g.count(|e| matches!(e, Event::EnteredAttacking { defender: C, .. })),
            2
        );
        g.pass_all();
        assert_eq!(g.st.player(B).life, 39);
        assert_eq!(g.st.player(C).life, 34);
        assert_eq!(g.st.player(A).life, 40);
    }
    assert_eq!(saved.st.state_hash(), s.st.state_hash());
    assert_eq!(&s.events[mark..], saved.events);
}

#[test]
fn cr_508_4a_a_missing_planeswalker_does_not_redirect_the_attacker() {
    for gone in [false, true] {
        let mut sc = scene();
        sc.card(A, Battlefield, "Forest");
        let attacker = sc.card(A, Battlefield, SCOUT);
        let planeswalker = sc.card(C, Battlefield, "Test Creek Warden");
        sc.counters(planeswalker, CounterKind::LOYALTY, 4);
        let mut s = Script::new(sc.build());
        s.pass_all()
            .pick("walker", |_, o| {
                *o == OptionDesc::AttackPlaneswalker {
                    attacker,
                    planeswalker,
                }
            })
            .pass_all();
        pay(&mut s, CAT, attacker);
        if gone {
            s.cast("Test Creek Cut")
                .target_object(planeswalker)
                .pass_all();
        }
        s.pass_all();
        let cat = s.find(A, Battlefield, CAT).unwrap();
        assert!(s.st.object(cat).tapped);
        let attacks = &s.st.combat.as_ref().unwrap().attackers;
        assert_eq!(attacks.len(), usize::from(!gone));
        if !gone {
            assert_eq!(attacks[0].planeswalker, Some(planeswalker));
        }
    }
}

#[test]
fn cr_506_3a_a_noncreature_enters_tapped_and_stays_out_of_combat() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Forest");
    let id = sc.card(A, Battlefield, SCOUT);
    let mut s = Script::new(sc.build());
    s.pass_all();
    attack(&mut s, id, C);
    s.pass_all();
    pay(&mut s, "Test Creek Bell", id);
    s.pass_all();
    let bell = s.find(A, Battlefield, "Test Creek Bell").unwrap();
    assert!(s.st.object(bell).tapped);
    assert!(s.st.combat.as_ref().unwrap().attackers.is_empty());
}

#[test]
fn cr_509_1h_missing_mana_prohibitions_and_blocked_attackers_prevent_sneak() {
    for (blocked, banned, mana) in [
        (true, false, true),
        (false, true, true),
        (false, false, false),
    ] {
        let mut sc = scene();
        if mana {
            sc.card(A, Battlefield, "Forest");
        }
        let attacker = sc.card(A, Battlefield, SCOUT);
        if banned {
            sc.card(B, Battlefield, "Test Creek Lock");
        }
        let blocker = sc.card(B, Battlefield, SCOUT);
        let mut s = Script::new(sc.build());
        s.pass_all();
        attack(&mut s, attacker, B);
        s.pass_all();
        if blocked {
            s.pick("block", |_, o| {
                *o == OptionDesc::Block { attacker, blocker }
            });
            s.cast("Test Creek Cut").target_object(blocker).pass_all();
        } else {
            s.respond(Response::Pick(vec![]));
        }
        assert!(!s.can_cast_with(SPELL));
        assert_eq!(s.can_cast_with(CAT), banned);
    }
    for invalid in ["K:Sneak:", "K:Sneak:X", "K:Sneak:G:Other", "K:Sneak:U"] {
        assert!(
            !forge_test_blockers(&LYNX.replace("K:Sneak:G", invalid)).is_empty(),
            "{invalid}"
        );
    }
}

const LESSON:&str="Name:Test Creek Lesson
ManaCost:1
Types:Enchantment Class
K:Class:2:0:AddStaticAbility$ Boost
SVar:Boost:Mode$ Continuous | EffectZone$ Battlefield | Affected$ Creature.YouCtrl | AddPower$ 1 | AddKeyword$ Menace | Secondary$ True | Description$ Text.
K:Class:3:0:AddStaticAbility$ Teach & Permit
SVar:Teach:Mode$ Continuous | EffectZone$ Battlefield | AffectedZone$ Graveyard | Affected$ Creature.YouOwn | AddKeyword$ Sneak:B | Secondary$ True | Description$ Text.
SVar:Permit:Mode$ Continuous | Affected$ Creature.YouCtrl | MayPlay$ True | EffectZone$ Battlefield | AffectedZone$ Graveyard | ValidSA$ Spell.Sneak | Secondary$ True | Description$ Text.
Oracle:Text.";
const CLASS: &str = "Test Creek Lesson";
const OTTER: &str = "Name:Test Creek Otter\nManaCost:4\nTypes:Creature Otter\nPT:3/3\nOracle:";
const PUPIL: &str = "Test Creek Otter";

fn lesson(level: u8, mana: &str) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[FOX, LYNX, SURPRISE, CUT, LESSON, OTTER], &[]),
        2225,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(A, Battlefield, &[CLASS, mana]);
    let fox = sc.card(A, Battlefield, SCOUT);
    sc.cards(A, Graveyard, &[CAT, SPELL, PUPIL]);
    sc.card(A, Hand, "Test Creek Cut");
    let mut s = Script::new(sc.build());
    for _ in 1..level {
        s.activate(CLASS).pass_all();
    }
    assert!(!s.can_cast_with(PUPIL));
    s.pass_all().pass_all();
    attack(&mut s, fox, B);
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::DeclareBlockers);
    s
}

#[test]
fn class_grants_a_price_and_allows_printed_sneak_but_only_on_creatures() {
    for (mana, name) in [("Swamp", PUPIL), ("Forest", CAT)] {
        let mut s = lesson(3, mana);
        let id = s.find(A, Battlefield, CLASS).unwrap();
        let rules = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            rules.contains("sneak {B}") && rules.contains("using their sneak abilities"),
            "{rules}"
        );
        assert!(!s.can_cast_with(SPELL));
        let fox = s.find(A, Battlefield, SCOUT).unwrap();
        pay(&mut s, name, fox);
        s.cast("Test Creek Cut")
            .target_object(id)
            .pass_all()
            .pass_all();
        let id = s.find(A, Battlefield, name).unwrap();
        assert!(s.st.object(id).tapped);
        assert_eq!(s.st.combat.as_ref().unwrap().attackers.len(), 1);
    }
}
#[test]
fn both_parts_require_the_live_class_at_level_three() {
    for mana in ["Swamp", "Forest"] {
        let s = lesson(2, mana);
        assert!(!s.can_cast_with(PUPIL));
        assert!(!s.can_cast_with(CAT));
        let mut s = lesson(3, mana);
        let id = s.find(A, Battlefield, CLASS).unwrap();
        s.cast("Test Creek Cut").target_object(id).pass_all();
        assert!(!s.can_cast_with(PUPIL));
        assert!(!s.can_cast_with(CAT));
    }
    for changed in [
        LESSON.replace("ValidSA$ Spell.Sneak", "ValidSA$ Spell"),
        LESSON.replace("Creature.YouOwn", "Card.YouOwn"),
        LESSON.replace("Sneak:B", "Sneak:X"),
        LESSON.replace("Teach & Permit", "Teach"),
    ] {
        assert!(!forge_test_blockers(&changed).is_empty(), "{changed}");
    }
}
