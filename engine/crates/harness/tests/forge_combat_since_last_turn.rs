//! D-2425. A player's last turn can precede several completed turns.
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WATCH: &str = "Name:Test Quiet Guard\nManaCost:0\nTypes:Creature Scout\nPT:1/3\nK:Flash\n\
    T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | TriggerZones$ Battlefield | CheckSVar$ Hits | SVarCompare$ EQ0 | Execute$ Study | TriggerDescription$ Text.\n\
    SVar:Hits:PlayerCountPropertyYou$BeenDealtCombatDamageSinceLastTurn\n\
    SVar:Study:DB$ Draw | SubAbility$ Tax\nSVar:Tax:DB$ LoseLife | LifeAmount$ 1\nOracle:Text.";
const FOG: &str = "Name:Test Quiet Fog\nManaCost:0\nTypes:Instant\nA:SP$ Fog | SpellDescription$ Text.\nOracle:Text.";
const EXTRA: &str = "Name:Test Quiet Turn\nManaCost:0\nTypes:Instant\nA:SP$ AddTurn | NumTurns$ 1 | SpellDescription$ Text.\nOracle:Text.";
const SPARK: &str = "Name:Test Quiet Spark\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 3 | SpellDescription$ Text.\nOracle:Text.";
const ZERO: &str = "Name:Test Quiet Sheep\nManaCost:0\nTypes:Creature Sheep\nPT:0/2\nOracle:Text.";
fn game(n: u8) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(n),
        forge_test_catalog(&[WATCH, FOG, EXTRA, SPARK, ZERO], &[]),
        2425,
    );
    for i in 0..n {
        sc.library(PlayerId(i), "Forest", 16);
    }
    sc.turn(A, Step::BeginningOfCombat);
    sc
}
fn advance(s: &mut Script, p: PlayerId, step: Step) {
    for _ in 0..200 {
        if s.st.turn.active == p && s.st.turn.step == step && s.kind() == ChoiceKind::Priority {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass_all(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            kind => panic!("unexpected {kind:?}"),
        };
    }
    panic!("missed {p:?} {step:?}");
}
fn hit(s: &mut Script, attacker: ObjectId, defender: PlayerId) {
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack { attacker, defender }
    });
    advance(s, A, Step::End);
}

fn reload(s: &mut Script) {
    let hash = s.st.state_hash();
    s.st = load_json(&save_json(&s.st)).unwrap();
    assert_eq!(s.st.state_hash(), hash);
}
fn assert_reward(s: &mut Script, p: PlayerId) {
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.stack[0].controller, p);
    let cards = s.st.zones.hands[p.index()].len();
    let life = s.st.player(p).life;
    reload(s);
    s.pass_all();
    assert_eq!(s.st.zones.hands[p.index()].len(), cards + 1);
    assert_eq!(s.st.player(p).life, life - 1);
}

// CR 500.7, 603.4. Two intervening turns, including an extra turn.
// The protected player's own extra turn begins a fresh window.
#[test]
fn a_hit_before_the_source_enters_survives_other_players_turns() {
    let mut sc = game(3);
    let id = sc.card(A, Battlefield, "Test Golem");
    sc.card(A, Hand, "Test Quiet Turn");
    sc.card(B, Battlefield, "Test Quiet Guard");
    sc.cards(C, Hand, &["Test Quiet Guard", "Test Quiet Turn"]);
    let mut s = Script::new(sc.build());
    hit(&mut s, id, C);
    assert!(s.st.player(C).took_combat_damage_this_turn);
    s.cast("Test Quiet Turn").pass_all();
    advance(&mut s, A, Step::Upkeep);
    assert!(!s.st.player(C).took_combat_damage_this_turn);
    assert!(save_json(&s.st).contains("combat_damage_since_last_turn"));
    reload(&mut s);
    advance(&mut s, B, Step::Upkeep);
    assert_reward(&mut s, B);
    advance(&mut s, B, Step::End);
    s.pass().cast("Test Quiet Guard").pass_all();
    advance(&mut s, C, Step::Upkeep);
    assert!(s.st.stack.is_empty());
    advance(&mut s, C, Step::End);
    s.cast("Test Quiet Turn").pass_all();
    advance(&mut s, C, Step::Upkeep);
    assert!(!save_json(&s.st).contains("combat_damage_since_last_turn"));
    assert_reward(&mut s, C);
}

#[test]
fn prevented_damage_zero_power_and_noncombat_damage_leave_the_reward() {
    for (attacker, fog) in [("Test Quiet Sheep", false), ("Test Golem", true)] {
        let mut sc = game(2);
        let id = sc.card(A, Battlefield, attacker);
        sc.card(B, Battlefield, "Test Quiet Guard");
        sc.cards(A, Hand, &["Test Quiet Spark", "Test Quiet Fog"]);
        let mut s = Script::new(sc.build());
        if fog {
            s.cast("Test Quiet Fog").pass_all();
        }
        hit(&mut s, id, B);
        assert_eq!(s.st.player(B).life, 40);
        s.cast("Test Quiet Spark").target_player(B).pass_all();
        assert_eq!(s.st.player(B).life, 37);
        assert!(!s.st.player(B).took_combat_damage_this_turn);
        advance(&mut s, B, Step::Upkeep);
        assert_reward(&mut s, B);
    }
}

#[test]
fn unused_catalog_entries_do_not_add_game_history() {
    let mut sc = game(2);
    let id = sc.card(A, Battlefield, "Test Golem");
    let mut s = Script::new(sc.build());
    hit(&mut s, id, B);
    assert!(s.st.player(B).took_combat_damage_this_turn);
    advance(&mut s, B, Step::Upkeep);
    assert!(!save_json(&s.st).contains("combat_damage_since_last_turn"));
    reload(&mut s);
}

#[test]
fn property_is_limited_to_the_controllers_upkeep_and_zero_comparison() {
    for bad in [
        WATCH.replace("EQ0", "GE2"),
        WATCH.replace("Upkeep", "End of Turn"),
        WATCH.replace("ValidPlayer$ You", "ValidPlayer$ Opponent"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// CR 603.4, 700.2. The physical card has a different front face.
// After defeating the battle, check damage on two successive upkeeps.
#[test]
fn the_back_face_alone_can_need_the_history() {
    const FRONT: &str = "Name:Test Quiet Siege\nManaCost:0\nTypes:Battle Siege\nDefense:3\n\
    T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Clear | TriggerDescription$ Text.\n\
    SVar:Clear:DB$ Charm | Choices$ One,Two | MinCharmNum$ 1 | CharmNum$ 2\n\
    SVar:One:DB$ DestroyAll | ValidCards$ Creature.Legendary | SpellDescription$ Text.\n\
    SVar:Two:DB$ DestroyAll | ValidCards$ Creature.nonLegendary | SpellDescription$ Text.\n\
    AlternateMode:DoubleFaced\nOracle:Text.\n\nALTERNATE\n\n";
    const HERO: &str = "Name:Test Quiet Hero\nManaCost:0\nTypes:Legendary Creature Knight\nPT:2/2\nK:Haste\nOracle:Haste";
    let siege = format!(
        "{FRONT}{}",
        WATCH
            .replace("ManaCost:0", "ManaCost:no cost\nColors:blue")
            .replace("K:Flash\n", "")
    );
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[&siege, SPARK, HERO], &[]),
        2425,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 16);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Hand, &["Test Quiet Siege", "Test Quiet Spark"]);
    sc.card(A, Battlefield, "Test Golem");
    sc.card(B, Battlefield, "Test Quiet Hero");
    sc.card(B, Hand, "Test Quiet Hero");
    let mut s = Script::new(sc.build());
    s.cast("Test Quiet Siege").pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseModes);
    s.respond(Response::Pick(vec![0, 1])).pass_all();
    assert!(s.find(A, Battlefield, "Test Golem").is_none());
    assert!(s.find(B, Battlefield, "Test Quiet Hero").is_none());
    s.cast("Test Quiet Spark")
        .target("Test Quiet Siege")
        .pass_all()
        .pass_all();
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
    s.respond(Response::Pick(vec![0])).pay().pass_all();
    assert!(s.find(A, Battlefield, "Test Quiet Guard").is_some());
    advance(&mut s, B, Step::PrecombatMain);
    s.cast("Test Quiet Hero").pass_all();
    advance(&mut s, B, Step::BeginningOfCombat);
    let attacker = s.find(B, Battlefield, "Test Quiet Hero").unwrap();
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker,
            defender: A,
        }
    });
    advance(&mut s, A, Step::Upkeep);
    assert_eq!(s.st.player(A).life, 38);
    assert!(s.st.stack.is_empty());
    advance(&mut s, B, Step::Upkeep);
    advance(&mut s, A, Step::Upkeep);
    assert_reward(&mut s, A);
}
