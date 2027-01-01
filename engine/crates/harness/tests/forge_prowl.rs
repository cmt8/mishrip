//! D-1571. See docs/rules-notes/d1571-prowl.md.
use card_model::{CreatureType, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, GameState, ObjectId, OptionDesc, PlayerId, Response,
    actions::{GameAction, execute},
    events::DamageTarget,
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const STUDY: &str = "Name:Test Trail Study\nManaCost:1 U\nTypes:Kindred Sorcery Fox\nK:Prowl:2 U\n\
A:SP$ Token | TokenAmount$ X | TokenScript$ test_scout | TokenOwner$ You | SubAbility$ After | SpellDescription$ Text.\n\
SVar:After:DB$ AddTurn | NumTurns$ 1 | ConditionDefined$ Self | ConditionPresent$ Card.prowled\n\
SVar:X:Count$BloodthirstAmount\nOracle:Text.";
const SCOUT: &str =
    "Name:Test Trail Scout\nManaCost:no cost\nTypes:Creature Scout\nColors:blue\nPT:1/1\nOracle:";
const THIEF: &str = "Name:Test Trail Thief\nManaCost:2 U\nTypes:Creature Bird Rogue\nPT:2/3\nK:Prowl:U\n\
T:Mode$ ChangesZone | Origin$ Stack | Destination$ Battlefield | ValidCard$ Card.Self+prowled | Execute$ Gift | TriggerDescription$ Text.\n\
SVar:Gift:DB$ Draw\nOracle:Text.";
const SCHOOL: &str = "Name:Test Trail School\nManaCost:1 U\nTypes:Creature Fox\nPT:1/3\n\
S:Mode$ Continuous | Affected$ Fox.YouCtrl+wasCast | AddKeyword$ Prowl:U | AffectedZone$ Stack | Description$ Text.\nOracle:Text.";
const FOX: &str =
    "Name:Test Trail Captain\nManaCost:5 U\nTypes:Creature Fox Rogue\nPT:4/3\nOracle:";
const BIRD: &str = "Name:Test Trail Bird\nManaCost:2 U\nTypes:Creature Bird\nPT:2/1\nOracle:";
const ANY: &str = "Name:Test Trail Mask\nManaCost:U\nTypes:Creature Shapeshifter\nPT:2/1\nK:Changeling\nOracle:Changeling";
const KILL: &str = "Name:Test Trail Cut\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Trail Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
const ROGUE: &str = "Name:Test Trail Rogue\nManaCost:U\nTypes:Creature Rogue\nPT:1/1\nOracle:";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[STUDY, THIEF, SCHOOL, FOX, BIRD, ANY, KILL, COPY, ROGUE],
            &[("test_scout", SCOUT)],
        ),
        1571,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 14);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, &["Island"; 3]);
    sc
}
fn hit(st: &mut GameState, source: ObjectId, player: PlayerId, combat: bool, amount: u32) {
    execute(
        st,
        GameAction::Damage {
            source,
            target: DamageTarget::Player(player),
            amount,
            combat,
            deathtouch: false,
            infect: false,
            wither: false,
        },
    );
}
fn until(s: &mut Script, p: PlayerId, step: Step) {
    for _ in 0..100 {
        if s.st.turn.active == p && s.st.turn.step == step && s.kind() == ChoiceKind::Priority {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            kind => panic!("unexpected {kind:?}"),
        };
    }
    panic!("missed {step:?}");
}
#[test]
fn any_shared_type_unlocks_the_printed_price_and_only_that_price_draws() {
    for (attacker, prowl) in [
        ("Test Trail Bird", true),
        ("Test Trail Captain", true),
        ("Test Trail Mask", true),
        ("Test Trail Rogue", false),
    ] {
        let mut sc = scene();
        let id = sc.card(A, Battlefield, attacker);
        let card = sc.card(A, Hand, "Test Trail Thief");
        sc.card(A, Hand, "Test Trail Cut");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(card)).join(" ");
        assert!(
            text.contains("Prowl {U}") && text.contains("if its prowl cost was paid"),
            "{text}"
        );
        assert!(!s.can_cast_with("Test Trail Thief"));
        s.pass_all().pass_all().pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker: id,
                defender: B,
            }
        });
        until(&mut s, A, Step::PostcombatMain);
        s.cast("Test Trail Cut").target_object(id).pass_all();
        assert!(s.can_cast_with("Test Trail Thief"));
        if prowl {
            s.cast_with("Test Trail Thief");
        } else {
            s.cast("Test Trail Thief");
        }
        s.pay().pass_all();
        if prowl {
            s.pass_all();
        }
        assert_eq!(s.st.zones.hands[A.index()].len(), usize::from(prowl));
        until(&mut s, B, Step::Upkeep);
        assert!(s.st.combat_damage_types_this_turn.is_empty());
    }
}
#[test]
fn a_grant_checks_the_spell_subtype_and_accepts_a_different_shared_type() {
    let mut sc = scene();
    let source = sc.card(A, Battlefield, "Test Trail School");
    let rogue = sc.card(A, Battlefield, "Test Trail Rogue");
    let card = sc.card(A, Hand, "Test Trail Captain");
    let bird = sc.card(A, Hand, "Test Trail Bird");
    let grant = |c| move |_: &Script, o: &OptionDesc| matches!(o,OptionDesc::LimitedCast{card,source:id,..} if *card==c && *id==source);
    let mut st = sc.build();
    let text = rules_text(st.card_def(source)).join(" ");
    assert!(
        text.contains("Fox spells you cast have prowl {U}"),
        "{text}"
    );
    assert!(!Script::new(st.clone()).has(grant(card)));
    hit(&mut st, rogue, B, true, 1);
    let mut s = Script::new(st);
    assert!(!s.can_cast("Test Trail Captain") && !s.has(grant(bird)));
    s.pick("granted prowl", grant(card));
    assert_eq!(s.kind(), ChoiceKind::PayMana);
    assert!(player_view(&s.st, C).decision.is_none());
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pay().pass_all();
        assert!(g.find(A, Battlefield, "Test Trail Captain").is_some());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn the_source_controller_must_match_even_with_another_players_changeling() {
    let mut sc = scene();
    let rogue = sc.card(A, Battlefield, "Test Trail Rogue");
    let fox = sc.card(A, Battlefield, "Test Trail Captain");
    let mask = sc.card(B, Battlefield, "Test Trail Mask");
    sc.card(A, Hand, "Test Trail School");
    sc.card(A, Hand, "Test Trail Study");
    sc.card(A, Hand, "Test Trail Captain");
    sc.card(A, Hand, "Test Trail Thief");
    sc.card(C, Battlefield, "Test Trail School");
    let mut st = sc.build();
    hit(&mut st, mask, C, true, 2);
    hit(&mut st, rogue, B, true, 1);
    hit(&mut st, fox, B, false, 2);
    hit(&mut st, fox, B, true, 0);
    let mut s = Script::new(load_json(&save_json(&st)).unwrap());
    assert!(
        s.st.combat_damage_types_this_turn
            .contains(CreatureType::named("Fox").unwrap())
    );
    assert!(!s.can_cast_with("Test Trail Study"));
    assert!(s.can_cast_with("Test Trail Thief"));
    assert!(!s.can_cast_with("Test Trail School"));
    assert!(!s.has(|_, o| matches!(o, OptionDesc::LimitedCast { .. })));
    s.cast("Test Trail Study").pay().pass_all();
    assert!(s.st.turn.extra_turns.is_empty());
    assert_eq!(
        s.st.zones
            .battlefield
            .iter()
            .filter(|&&id| s.name(id) == "Test Trail Scout")
            .count(),
        5
    );
}
#[test]
fn damage_to_the_caster_is_excluded_and_the_copy_remembers_the_price() {
    let mut sc = scene();
    let fox = sc.card(A, Battlefield, "Test Trail Captain");
    let study = sc.card(A, Hand, "Test Trail Study");
    sc.card(A, Hand, "Test Trail Echo");
    let mut st = sc.build();
    hit(&mut st, fox, B, true, 2);
    hit(&mut st, fox, C, false, 1);
    hit(&mut st, fox, A, false, 3);
    let mut s = Script::new(st);
    let text = rules_text(s.st.card_def(study)).join(" ");
    assert!(
        text.contains("damage dealt to your opponents")
            && text.contains("if its prowl cost was paid"),
        "{text}"
    );
    s.cast_with("Test Trail Study")
        .pay()
        .cast("Test Trail Echo")
        .target("Test Trail Study")
        .pass_all()
        .pass_all();
    assert_eq!(s.st.turn.extra_turns.len(), 1);
    s.pass_all();
    assert_eq!(s.st.turn.extra_turns.len(), 2);
    assert_eq!(
        s.st.zones
            .battlefield
            .iter()
            .filter(|&&id| s.name(id) == "Test Trail Scout")
            .count(),
        6
    );
}
#[test]
fn invalid_prices_grants_and_trigger_origins_stay_blocked() {
    for script in [
        THIEF.replace("Prowl:U", "Prowl:X U"),
        THIEF.replace("Origin$ Stack", "Origin$ Graveyard"),
        THIEF.replace("Prowl:U", "Prowl:PayLife<1>"),
        THIEF.replace("K:Prowl:U\n", ""),
        SCHOOL.replace("YouCtrl", "OppCtrl"),
        SCHOOL.replace("Prowl:U", "Prowl:U | CheckSVar$ Other"),
        SCHOOL.replace("AffectedZone$ Stack", "AffectedZone$ Hand"),
        SCHOOL.replace("Prowl:U", "Prowl:X"),
    ] {
        assert!(!forge_test_blockers(&script).is_empty(), "{script}");
    }
}
