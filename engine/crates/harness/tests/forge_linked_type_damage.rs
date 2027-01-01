//! D-2811. CR 205.2a, 305.1, 400.7, 603.4, 607.2a, 607.3 and 608.2a,h.
use card_model::{AbilityDef, CardScript, Condition, Trigger, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const HOST: &str = "Test Crypt Cat";
const GOLEM: &str = "Test Crypt Golem";
const TOOL: &str = "Test Bronze Mask";
const WATCH: &str = "Name:Test Crypt Cat\nManaCost:0\nTypes:Creature Cat\nPT:1/3\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Claim | TriggerDescription$ Text.\n\
SVar:Claim:DB$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ChangeType$ Card | ChangeNum$ 1 | Mandatory$ True | Hidden$ True\n\
T:Mode$ LandPlayed | ValidCard$ Land.sharesCardTypeWith ValidExile Card.ExiledWithSource | TriggerZones$ Battlefield | Execute$ Bite | TriggerDescription$ Text.\n\
T:Mode$ SpellCast | ValidCard$ Card.sharesCardTypeWith ValidExile Card.ExiledWithSource | ValidActivatingPlayer$ Player | TriggerZones$ Battlefield | Execute$ Bite | Secondary$ True | TriggerDescription$ Text.\n\
SVar:Bite:DB$ DealDamage | Defined$ TriggeredCardController | NumDmg$ 2 | ConditionDefined$ TriggeredCardLKICopy | ConditionPresent$ Card.sharesCardTypeWith ValidExile Card.ExiledWithSource\nOracle:Text.";
const BOTH: &str = "Name:Test Crypt Golem\nManaCost:0\nTypes:Artifact Creature Golem\nPT:1/2\nK:Flash\nOracle:Flash";
const MASK: &str = "Name:Test Bronze Mask\nManaCost:0\nTypes:Artifact\nOracle:";
const COUNTER: &str = "Name:Test Bronze Snare\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const REMOVE: &str = "Name:Test Bronze Blade\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const PULL: &str = "Name:Test Bronze Hook\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Card.faceUp | Origin$ Exile | ChangeNum$ 1 | Destination$ Graveyard\nOracle:Text.";
const CHANGE: &str = "Name:Test Mountain Mist\nManaCost:0\nTypes:Instant\nA:SP$ Animate | ValidTgts$ Land | Types$ Enchantment | RemoveCardTypes$ True | Duration$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const PUT: &str = "Name:Test Mountain Stream\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Hand | Destination$ Battlefield | ChangeType$ Land | ChangeNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(
            &[WATCH, BOTH, MASK, COUNTER, REMOVE, PULL, CHANGE, PUT, ECHO],
            &[],
        ),
        2811,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PostcombatMain);
    sc.card(A, Hand, HOST);
    sc.card(B, Hand, GOLEM);
    sc
}
fn claim(s: &mut Script, owner: PlayerId, name: &str) -> ObjectId {
    s.cast(HOST).pass_all();
    let subject = s.st.stack[0].subject.unwrap();
    assert!(s.st.stack[0].targets.iter().all(Vec::is_empty));
    s.pass_all();
    if s.kind() != ChoiceKind::Priority {
        let card = s.find(owner, Graveyard, name).unwrap();
        s.pick("claim", |_, o| *o == OptionDesc::Card { card });
    }
    assert!(s.find(owner, Exile, name).is_some());
    subject
}
fn damage(s: &Script, id: ObjectId) -> usize {
    s.count(|e| matches!(e,Event::DamageDealt{source,amount:2,..} if *source==id))
}
#[test]
fn two_shared_card_types_trigger_once_and_departures_keep_the_original_event() {
    for action in ["Test Bronze Snare", "Test Bronze Blade"] {
        let mut sc = scene();
        sc.card(A, Graveyard, "Forest");
        sc.card(B, Graveyard, GOLEM);
        sc.card(A, Hand, action);
        let mut s = Script::new(sc.build());
        let cat = claim(&mut s, B, GOLEM);
        let text = rules_text(s.st.card_def(cat)).join(" ");
        assert!(
            text.contains("plays a land")
                && text.contains("casts a spell")
                && text.contains("shares a card type with the exiled card"),
            "{text}"
        );
        s.pass().cast(GOLEM);
        assert_eq!(s.st.stack.len(), 2);
        s.pass()
            .cast(action)
            .target(if action == "Test Bronze Snare" {
                GOLEM
            } else {
                HOST
            })
            .pass_all();
        let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut restored] {
            g.pass_all();
            assert_eq!(g.st.player(A).life, 20);
            assert_eq!(g.st.player(B).life, 18);
            assert_eq!(damage(g, cat), 1);
        }
        assert_eq!(s.st.state_hash(), restored.st.state_hash());
    }
}
#[test]
fn a_card_that_left_exile_no_longer_supplies_its_types() {
    let mut sc = scene();
    sc.card(B, Graveyard, TOOL);
    sc.card(A, Hand, "Test Bronze Hook");
    let mut s = Script::new(sc.build());
    let cat = claim(&mut s, B, TOOL);
    let linked = s.find(B, Exile, TOOL).unwrap();
    s.pass().cast(GOLEM);
    assert_eq!(s.st.stack.len(), 2);
    s.pass()
        .cast("Test Bronze Hook")
        .target_object(linked)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert!(s.find(B, Graveyard, TOOL).is_some());
    assert_eq!(damage(&s, cat), 0);
}
#[test]
fn separate_watchers_use_separate_linked_cards() {
    let mut sc = scene();
    sc.cards(A, Hand, &[HOST, TOOL, "Forest"]);
    sc.cards(B, Graveyard, &["Mountain", TOOL]);
    let mut s = Script::new(sc.build());
    let a = claim(&mut s, B, "Mountain");
    let b = claim(&mut s, B, TOOL);
    s.cast(TOOL);
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert_eq!((damage(&s, a), damage(&s, b)), (0, 1));
    let card = s.find(A, Hand, "Forest").unwrap();
    s.pick("land", |_, o| *o == OptionDesc::PlayLand { card });
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!((damage(&s, a), damage(&s, b)), (1, 1));
    assert_eq!(s.st.player(A).life, 16);
}
#[test]
fn ordinary_entry_is_not_a_land_play_and_a_land_can_change_type_in_response() {
    let mut sc = scene();
    sc.card(B, Graveyard, "Swamp");
    let card = sc.card(A, Hand, "Island");
    let other = sc.card(A, Hand, "Mountain");
    sc.cards(A, Hand, &["Test Mountain Stream", "Test Mountain Mist"]);
    let mut s = Script::new(sc.build());
    let cat = claim(&mut s, B, "Swamp");
    s.cast("Test Mountain Stream")
        .pass_all()
        .pick("put", |_, o| *o == OptionDesc::Card { card: other });
    assert!(s.st.stack.is_empty());
    s.pick("land", |_, o| *o == OptionDesc::PlayLand { card });
    assert_eq!(s.st.stack.len(), 1);
    s.cast("Test Mountain Mist")
        .target("Island")
        .pass_all()
        .pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(damage(&s, cat), 0);
}
#[test]
fn a_missing_exile_or_wrong_event_cannot_form_a_link() {
    assert!(forge_test_blockers(WATCH).is_empty());
    for bad in [
        WATCH.replace("Mandatory$ True", "Mandatory$ False"),
        WATCH.replace("Secondary$ True", "Secondary$ False"),
        WATCH.replace("TriggeredCardLKICopy", "Targeted"),
        WATCH.replace("NumDmg$ 2", "NumDmg$ X"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
    let catalog = forge_test_catalog(&[WATCH], &[]);
    let mut script = CardScript {
        verified: true,
        tests: vec!["bite".into()],
        card: catalog.get(catalog.find(HOST).unwrap()).clone(),
    };
    let AbilityDef::Triggered {
        when,
        intervening_if: Some(Condition::SharesCardTypeWithLinkedExile),
        ..
    } = &mut script.card.abilities[1]
    else {
        panic!()
    };
    *when = Trigger::Scry;
    assert!(
        card_db::validate(&script, card_db::Strictness::Strict)
            .iter()
            .any(|e| e.contains("linked type damage"))
    );
}

const ECHO: &str = "Name:Test Bronze Lens\nManaCost:1\nTypes:Artifact\nA:AB$ CopySpellAbility | Cost$ T | TargetType$ Triggered | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Text.";
#[test]
fn a_copied_entry_can_link_multiple_cards_for_a_single_trigger() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Bronze Lens");
    let a = sc.card(A, Graveyard, TOOL);
    sc.card(B, Graveyard, GOLEM);
    sc.card(A, Hand, "Test Bronze Hook");
    let mut s = Script::new(sc.build());
    s.cast(HOST).pass_all();
    let trigger = s.st.stack[0].id;
    let cat = s.st.stack[0].subject.unwrap();
    s.activate("Test Bronze Lens")
        .target_object(trigger)
        .pay()
        .pass_all()
        .pass_all();
    s.pick("first card", |_, o| *o == OptionDesc::Card { card: a })
        .pass_all();
    if s.kind() != ChoiceKind::Priority {
        s.pick("other card", |_, o| matches!(o, OptionDesc::Card { .. }));
    }
    let link = s.find(A, Exile, TOOL).unwrap();
    assert!(s.find(B, Exile, GOLEM).is_some());
    s.pass().cast(GOLEM);
    assert_eq!(s.st.stack.len(), 2);
    s.pass()
        .cast("Test Bronze Hook")
        .target_object(link)
        .pass_all()
        .pass_all();
    assert_eq!(damage(&s, cat), 1);
}
