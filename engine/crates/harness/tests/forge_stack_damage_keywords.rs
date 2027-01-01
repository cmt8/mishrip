//! D-1814. Stack grants operate on the triggering spell and only that spell.
use card_model::describe::rules_text;
use engine_core::{GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WATCH:&str="Name:Test Splinter Font
ManaCost:2
Types:Artifact
T:Mode$ SpellCast | TriggerZones$ Battlefield | ValidCard$ Instant,Sorcery | ValidActivatingPlayer$ You | Execute$ Choose | TriggerDescription$ Text.
SVar:Choose:DB$ Charm | Choices$ Charge,Birth
SVar:Charge:DB$ Pump | Defined$ TriggeredCard | KW$ Deathtouch & Lifelink | PumpZone$ Stack | SpellDescription$ Text.
SVar:Birth:DB$ Token | TokenScript$ test_crackle | TokenOwner$ You | SpellDescription$ Text.
Oracle:Text.";
const TOKEN:&str="Name:Test Crackle
ManaCost:no cost
Types:Creature Elemental
PT:1/1
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self | Execute$ Burn | TriggerDescription$ Text.
SVar:Burn:DB$ DealDamage | Defined$ Opponent | NumDmg$ 1
Oracle:Text.";
const BURN: &str = "Name:Test Fleck\nManaCost:0\nTypes:Sorcery\nA:SP$ DealDamage | ValidTgts$ Creature | NumDmg$ 1\nOracle:Text.";
const PULSE: &str = "Name:Test Bolt\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | Defined$ Opponent | NumDmg$ 3\nOracle:Text.";
const BIG: &str = "Name:Test Tower Beast\nManaCost:1\nTypes:Creature Beast\nPT:2/6\nOracle:Text.";
const KILL: &str = "Name:Test Crack\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent\nOracle:Text.";
const STOP: &str = "Name:Test Fast Stop\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card\nOracle:Text.";

fn scene() -> Script {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(
            &[WATCH, BURN, PULSE, BIG, KILL, STOP],
            &[("test_crackle", TOKEN)],
        ),
        1814,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Battlefield, "Test Splinter Font");
    sc.card(B, Battlefield, "Test Tower Beast");
    sc.cards(A, Hand, &["Test Fleck", "Test Bolt"]);
    sc.cards(B, Hand, &["Test Crack", "Test Fast Stop", "Test Bolt"]);
    Script::new(sc.build())
}

#[test]
fn cr_113_7a_and_702_2_grant_survives_source_and_kills_with_one_damage() {
    let mut s = scene();
    let src = s.find(A, Battlefield, "Test Splinter Font").unwrap();
    let text = rules_text(s.st.card_def(src)).join(" ").to_lowercase();
    assert!(
        text.contains("deathtouch") && text.contains("lifelink"),
        "{text}"
    );
    s.cast("Test Fleck").target("Test Tower Beast").mode(0);
    s.pass()
        .cast("Test Crack")
        .target_object(src)
        .pass_all()
        .pass_all();
    assert!(s.find(A, Graveyard, "Test Splinter Font").is_some());
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert!(g.find(B, Graveyard, "Test Tower Beast").is_some());
        assert_eq!(g.st.player(A).life, 21);
        g.cast("Test Bolt").pass_all();
        assert_eq!(g.st.player(A).life, 21);
        assert_eq!(g.st.player(B).life, 17);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn cr_700_2_token_mode_never_grants_damage_keywords() {
    let mut s = scene();
    s.cast("Test Fleck")
        .target("Test Tower Beast")
        .mode(1)
        .pass_all()
        .pass_all();
    assert!(s.find(B, Battlefield, "Test Tower Beast").is_some());
    let token = s.find(A, Battlefield, "Test Crackle").unwrap();
    s.pass()
        .cast("Test Crack")
        .target_object(token)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(B).life, 19);
    assert_eq!(s.st.player(A).life, 20);
}

#[test]
fn cr_702_15_only_the_still_present_spell_gets_lifelink() {
    for counter in [true, false] {
        let mut s = scene();
        s.cast("Test Bolt").mode(0);
        if counter {
            s.pass()
                .cast("Test Fast Stop")
                .target("Test Bolt")
                .pass_all();
        }
        s.pass_all();
        if !counter {
            s.pass_all();
        }
        s.pass().cast("Test Bolt").pass_all();
        assert_eq!(s.st.player(A).life, if counter { 17 } else { 20 });
        assert_eq!(s.st.player(B).life, if counter { 20 } else { 17 });
    }
}

#[test]
fn reject_wrong_subject_extra_pump_and_unchecked_keyword() {
    for (a, b) in [
        ("Instant,Sorcery", "Creature"),
        ("TriggeredCard", "Self"),
        ("PumpZone$ Stack", "PumpZone$ Graveyard"),
        ("Deathtouch & Lifelink", "Deathtouch & Flying"),
        ("KW$", "NumAtt$ 1 | KW$"),
    ] {
        let bad = WATCH.replacen(a, b, 1);
        let lib = card_db::forge::Library::build(
            &[("test".into(), bad)],
            &[("test_crackle".into(), TOKEN.into())],
            None,
        );
        assert!(!lib.blocked.is_empty(), "{b}");
    }
}
