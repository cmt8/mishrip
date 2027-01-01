//! D-947. See docs/rules-notes/d947-linked-entry.md.
use card_model::{CounterKind, Keyword, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId,
    layers::chars,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield as Field, Exile, Graveyard, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const CAGE: &str = "Name:Test Lantern Cage\nManaCost:3\nTypes:Artifact\n\
 A:AB$ ChangeZone | Cost$ 0 | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\n\
 A:AB$ ChangeZoneAll | Cost$ Sac<1/CARDNAME> | Origin$ Exile | Destination$ Battlefield | GainControl$ True | ChangeType$ Creature.ExiledWithSource | WithCountersType$ Flying | StaticEffect$ Form | SorcerySpeed$ True | SpellDescription$ Text.\n\
 SVar:Form:Mode$ Continuous | Affected$ Card.IsRemembered | AddType$ Bird | SetPower$ 2 | SetToughness$ 1\nOracle:Bring them to the battlefield under your control.";
const BUG: &str = "Name:Test Lantern Beetle\nManaCost:2\nTypes:Creature Insect\nPT:5/4\nK:etbCounter:P1P1:1\nOracle:Text.";
const WATCH: &str = "Name:Test Bird Watcher\nManaCost:2\nTypes:Creature Scout\nPT:1/3\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Bird.YouCtrl | TriggerZones$ Battlefield | Execute$ Welcome | TriggerDescription$ Text.\n\
 SVar:Welcome:DB$ GainLife | LifeAmount$ 3\nOracle:Text.";
const COPY: &str = "Name:Test Lantern Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[CAGE, BUG, WATCH, COPY], &[]),
        947,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn activate(s: &mut Script, src: ObjectId, i: u16) {
    s.pick("cage ability", |_,o|matches!(o,OptionDesc::ActivateAbility{source,ability} if *source==src && ability.index==i));
}
fn store(s: &mut Script, src: ObjectId, card: ObjectId) {
    activate(s, src, 0);
    s.target_object(card).pass_all();
}

#[test]
fn cr_113_7a_611_2e_enter_before_triggers_with_their_effect_even_after_sacrificing_the_source() {
    let mut sc = scene();
    let cages = sc.cards(A, Field, &["Test Lantern Cage"; 2]);
    sc.card(A, Field, "Test Bird Watcher");
    let bugs = sc.cards(B, Graveyard, &["Test Lantern Beetle"; 2]);
    let land = sc.card(A, Graveyard, "Forest");
    sc.card(A, Hand, "Test Lantern Echo");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(cages[0])).join(" ");
    assert!(
        text.contains("a flying counter on each of them")
            && text.contains("Bird")
            && text.contains("2/1"),
        "{text}"
    );
    let life = s.st.player(A).life;
    store(&mut s, cages[0], bugs[0]);
    store(&mut s, cages[0], land);
    store(&mut s, cages[1], bugs[1]);
    activate(&mut s, cages[0], 1);
    assert!(s.find(A, Graveyard, "Test Lantern Cage").is_some());
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert!(g.find(A, Exile, "Forest").is_some());
        assert!(g.find(B, Exile, "Test Lantern Beetle").is_some());
        let beetle = g.find(B, Field, "Test Lantern Beetle").unwrap();
        let c = chars(&g.st, beetle);
        assert_eq!(c.controller, A);
        assert!(c.has_subtype("Insect") && c.has_subtype("Bird"));
        assert_eq!((c.power, c.toughness), (Some(3), Some(2)));
        assert!(c.has(Keyword::Flying));
        assert_eq!(
            g.st.object(beetle)
                .counters_of(CounterKind::of_keyword(Keyword::Flying).unwrap()),
            1
        );
        assert_eq!(g.st.stack.len(), 1);
        g.pass_all();
        assert_eq!(g.st.player(A).life, life + 3);
        g.cast("Test Lantern Echo")
            .target_object(beetle)
            .pay()
            .pass_all();
        let token = *g
            .st
            .zones
            .battlefield
            .iter()
            .find(|&&id| g.st.object(id).is_token)
            .unwrap();
        let copy = chars(&g.st, token);
        assert_eq!((copy.power, copy.toughness), (Some(6), Some(5)));
        assert!(!copy.has_subtype("Bird") && !copy.has(Keyword::Flying));
        assert!(g.st.stack.is_empty());
    }
}

#[test]
fn cr_607_2a_each_link_collects_every_card_it_exiled_even_across_owners() {
    let mut sc = scene();
    let cage = sc.card(A, Field, "Test Lantern Cage");
    let own = sc.card(A, Graveyard, "Test Lantern Beetle");
    let other = sc.card(B, Graveyard, "Test Lantern Beetle");
    let unlinked = sc.card(B, Exile, "Test Lantern Beetle");
    let mut s = Script::new(sc.build());
    store(&mut s, cage, own);
    store(&mut s, cage, other);
    activate(&mut s, cage, 1);
    s.pass_all();
    assert_eq!(s.st.zones.exile, vec![unlinked]);
    for p in [A, B] {
        let beetle = s.find(p, Field, "Test Lantern Beetle").unwrap();
        assert!(chars(&s.st, beetle).has_subtype("Bird"));
        assert_eq!(chars(&s.st, beetle).controller, A);
    }
}

#[test]
fn a_nonmatching_link_and_unsupported_entry_effects_stay_blocked() {
    let exile = CAGE
        .lines()
        .find(|l| l.starts_with("A:AB$ ChangeZone "))
        .unwrap();
    for card in [
        CAGE.replace(exile, ""),
        CAGE.replace(exile, &format!("{exile}\n{exile}")),
        CAGE.replace("ValidTgts$ Card", "ValidTgts$ Player"),
        CAGE.replace("Affected$ Card.IsRemembered", "Affected$ Creature.YouCtrl"),
        CAGE.replace("SetPower$ 2", "SetPower$ X"),
        CAGE.replace(
            "WithCountersType$ Flying",
            "WithCountersType$ Flying | WithCountersAmount$ X",
        ),
        CAGE.replace("SetPower$ 2", "SetPower$ 2 | FutureConstraint$ True"),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}
