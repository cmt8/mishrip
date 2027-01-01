//! D-609. See docs/rules-notes/d609-graveyard-events.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SWIFT: &str = "Test Pale Ghost";
const GHOST: &str = "Name:Test Pale Ghost\nManaCost:B B\nTypes:Creature Spirit\nPT:1/1\nK:Haste\nK:Shadow\n\
 T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Creature.YouOwn+Other | OptionalDecider$ You | TriggerZones$ Graveyard | Execute$ Back | TriggerDescription$ Text.\n\
 SVar:Back:AB$ ChangeZone | Cost$ B | Defined$ Self | Origin$ Graveyard | Destination$ Battlefield\n\
 Oracle:Haste\\nShadow\\nWhenever another creature is put into your graveyard from the battlefield, you may pay {B}. If you do, return Test Pale Ghost from your graveyard to the battlefield.";
const ROGUE: &str = "Test Bone Thief";
const THIEF: &str = "Name:Test Bone Thief\nManaCost:B\nTypes:Creature Rogue\nPT:2/2\n\
 S:Mode$ CantBlock | ValidCard$ Card.Self | Description$ Text.\n\
 T:Mode$ CommitCrime | ValidPlayer$ You | TriggerZones$ Graveyard | Execute$ Rise | TriggerDescription$ Text.\n\
 SVar:Rise:AB$ ChangeZone | Cost$ B | Origin$ Graveyard | Destination$ Battlefield\n\
 Oracle:Test Bone Thief can't block.\\nWhenever you commit a crime, you may pay {B}. If you do, return Test Bone Thief from your graveyard to the battlefield.";
const FOX: &str = "Test Bone Fox";
const BODY: &str = "Name:Test Bone Fox\nManaCost:0\nTypes:Creature Fox\nPT:2/2\nOracle:";
const WIND: &str = "Name:Test Grave Wind\nManaCost:0\nTypes:Instant\nA:SP$ DestroyAll | ValidCards$ Creature | SpellDescription$ Text.\nOracle:Destroy all creatures.";
const KILL: &str = "Name:Test Grave Grip\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Grave Loan\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const ICE: &str = "Name:Test Cold Call\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | ValidTgts$ Player | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const PRICE: &str = "Name:Test Last Call\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | Cost$ 0 Sac<1/Creature> | ValidTgts$ Player | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GHOST, THIEF, BODY, WIND, KILL, TAKE, ICE, PRICE], &[]),
        609,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
        sc.card(p, Battlefield, "Swamp");
        sc.card(p, Hand, "Test Cold Call");
    }
    sc.cards(
        A,
        Hand,
        &[
            "Test Grave Wind",
            "Test Grave Grip",
            "Test Grave Loan",
            "Test Last Call",
        ],
    );
    sc
}
fn pay(s: &mut Script, yes: bool) {
    assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
    s.pick("decision", |_, o| {
        *o == if yes {
            OptionDesc::Accept
        } else {
            OptionDesc::Decline
        }
    })
    .pay();
}
#[test]
fn a_sacrifice_cost_can_put_the_card_in_the_graveyard_before_the_crime() {
    let mut sc = scene();
    sc.card(A, Battlefield, ROGUE);
    sc.card(B, Graveyard, ROGUE);
    let mut s = Script::new(sc.build());
    s.cast("Test Last Call").target_player(B);
    if s.kind() == ChoiceKind::Sacrifice {
        s.respond(Response::Pick(vec![0]));
    }
    s.pay();
    assert_eq!(s.st.stack.len(), 2);
    let id = s.find(A, Graveyard, ROGUE).unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(text.contains("Whenever you commit a crime, you may pay {B}. If you do, return this card from your graveyard"),"{text}");
    s.pass_all();
    assert!(player_view(&s.st, B).decision.is_none());
    let n = s.events.len();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        pay(g, true);
        assert!(g.find(A, Battlefield, ROGUE).is_some());
        assert!(g.find(B, Graveyard, ROGUE).is_some());
        g.pass_all();
        assert_eq!(g.st.player(B).life, 39);
    }
    assert_eq!(&s.events[n..], saved.events);
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn neither_a_noncrime_nor_another_players_crime_qualifies() {
    let mut sc = scene();
    let src = sc.card(A, Graveyard, ROGUE);
    sc.card(B, Battlefield, ROGUE);
    let mut s = Script::new(sc.build());
    s.cast("Test Cold Call").target_player(A).pass_all();
    s.pass().cast("Test Cold Call").target_player(A).pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.find(A, Graveyard, ROGUE), Some(src));
}
#[test]
fn a_graveyard_watch_sees_only_later_deaths_and_triggers_for_each_owned_creature() {
    for already in [false, true] {
        let mut sc = scene();
        let src = sc.card(A, if already { Graveyard } else { Battlefield }, SWIFT);
        sc.cards(A, Battlefield, &[FOX, FOX]);
        sc.card(B, Battlefield, FOX);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(src)).join(" ");
        assert!(
            text.contains(
                "Whenever another creature is put into your graveyard from the battlefield"
            ),
            "{text}"
        );
        s.cast("Test Grave Wind").pass_all().keep_graveyard_order();
        if already {
            assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
            s.respond(Response::Order(vec![0, 1]));
            assert_eq!(s.st.stack.len(), 2);
            s.pass_all();
            pay(&mut s, false);
            s.pass_all();
            pay(&mut s, true);
            assert!(s.find(A, Battlefield, SWIFT).is_some());
        } else {
            assert!(s.st.stack.is_empty());
            assert!(s.find(A, Graveyard, SWIFT).is_some());
        }
    }
}
#[test]
fn a_borrowed_creature_goes_to_its_owners_graveyard() {
    let mut sc = scene();
    for p in [A, B] {
        sc.card(p, Graveyard, SWIFT);
    }
    sc.card(B, Battlefield, FOX);
    let mut s = Script::new(sc.build());
    s.cast("Test Grave Loan").target(FOX).pass_all();
    s.cast("Test Grave Grip").target(FOX).pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.who(), B);
    pay(&mut s, true);
    assert!(s.find(B, Battlefield, SWIFT).is_some());
    assert!(s.find(A, Graveyard, SWIFT).is_some());
}
#[test]
fn unsupported_origins_payers_and_costs_stay_blocked() {
    for bad in [
        THIEF.replace("ValidPlayer$ You", "ValidPlayer$ Opponent"),
        THIEF.replace("Cost$ B", "Cost$ G"),
        THIEF.replace("Origin$ Graveyard", "Origin$ Hand"),
        THIEF.replace("Destination$ Battlefield", "Destination$ Hand"),
        THIEF.replace("TriggerZones$ Graveyard", "TriggerZones$ Battlefield"),
        GHOST.replace("Creature.YouOwn+Other", "Creature.YouCtrl+Other"),
        GHOST.replace("OptionalDecider$ You", "OptionalDecider$ Opponent"),
        GHOST.replace("Defined$ Self", "Defined$ TriggeredCard"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
