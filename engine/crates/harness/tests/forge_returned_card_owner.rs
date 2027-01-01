//! D-2370. See docs/rules-notes/d2370-returned-card-owner.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, stack::Target, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SPELL: &str = "Test Cedar Wind";
const WIND:&str="Name:Test Cedar Wind
ManaCost:0
Types:Instant
A:SP$ ChangeZone | ValidTgts$ Permanent.nonLand+!token+YouCtrl | TargetMin$ 0 | TargetMax$ Limit | Origin$ Battlefield | Destination$ Hand | RememberChanged$ True | SubAbility$ Study | SpellDescription$ Text.
SVar:Study:DB$ Draw | NumCards$ Total | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
SVar:Limit:Count$Valid Permanent.nonLand+!token+YouCtrl
SVar:Total:Remembered$Valid Card.YouOwn
Oracle:Choose any number of target permanents you control.";
const PUP: &str = "Name:Test Cedar Pup\nManaCost:G\nTypes:Creature Dog\nPT:1/1\nOracle:";
const BELL: &str = "Name:Test Cedar Bell\nManaCost:2\nTypes:Artifact\nOracle:";
const BIRD: &str =
    "Name:Test Cedar Bird\nManaCost:1\nTypes:Legendary Creature Bird\nPT:1/3\nOracle:";
const TAKE: &str = "Name:Test Cedar Claim\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const BREAK: &str = "Name:Test Cedar Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const ONE:&str="Name:Test Cedar Key
ManaCost:1
Types:Creature Elf
PT:1/2
A:AB$ Meld | Primary$ Test Cedar Key | Secondary$ Test Cedar Lock | Name$ Test Cedar Door | Cost$ 0 | ConditionPresent$ Card.Self+YouCtrl+YouOwn | ConditionCheckSVar$ Count | SpellDescription$ Text.
SVar:Count:Count$Valid Creature.YouCtrl+YouOwn+namedTest Cedar Lock
MeldPair:Test Cedar Lock
AlternateMode:Meld
Oracle:Text.

ALTERNATE

Name:Test Cedar Door
ManaCost:no cost
Types:Creature Elf
PT:4/4
Oracle:Text.";
const TWO: &str = "Name:Test Cedar Lock\nManaCost:1\nTypes:Creature Elf\nPT:1/2\nMeldPair:Test Cedar Key\nAlternateMode:Meld\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[WIND, PUP, BELL, BIRD, TAKE, BREAK, ONE, TWO], &[]),
        2370,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Hand, SPELL);
    sc
}
fn draws(s: &Script) -> usize {
    8 - s.st.zones.libraries[A.index()].len()
}

#[test]
fn legal_targets_count_cards_returned_to_our_hand_only() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Forest");
    let token = sc.card(A, Battlefield, "Test Cedar Pup");
    sc.st.objects.get_mut(&token).unwrap().is_token = true;
    let stolen = sc.card(B, Battlefield, "Test Cedar Pup");
    sc.card(B, Battlefield, "Test Cedar Bell");
    let bell = sc.card(A, Battlefield, "Test Cedar Bell");
    sc.card(A, Hand, "Test Cedar Claim");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, SPELL).unwrap())).join(" ");
    assert!(
        text.contains("any number") && text.contains("cards you own"),
        "{text}"
    );
    s.cast("Test Cedar Claim")
        .target_object(stolen)
        .pay()
        .pass_all();
    s.cast(SPELL);
    assert_eq!(s.options().len(), 2);
    for id in [bell, stolen] {
        assert!(s.options().contains(&OptionDesc::Target {
            target: Target::Object(id)
        }));
    }
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut copy] {
        g.respond(Response::Pick(vec![1, 0])).pay().pass_all();
        assert!(g.find(A, Hand, "Test Cedar Bell").is_some());
        assert!(g.find(B, Hand, "Test Cedar Pup").is_some());
        assert_eq!(g.st.object(token).zone, Battlefield);
        assert_eq!(draws(g), 1);
    }
    assert_eq!(save_json(&s.st), save_json(&copy.st));
}

#[test]
fn command_zone_instead_of_hand_prevents_the_draw() {
    let mut sc = scene();
    let id = sc.commander(A, Battlefield, "Test Cedar Bird");
    let mut s = Script::new(sc.build());
    s.cast(SPELL).target_object(id).pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
    s.pick("command", |_, o| *o == OptionDesc::Accept);
    assert!(s.find(A, Command, "Test Cedar Bird").is_some());
    assert_eq!(draws(&s), 0);
}

#[test]
fn a_melded_target_returns_two_cards_and_draws_two() {
    let mut sc = scene();
    sc.cards(A, Battlefield, &["Test Cedar Key", "Test Cedar Lock"]);
    let mut s = Script::new(sc.build());
    s.activate("Test Cedar Key").pay().pass_all();
    s.cast(SPELL).target("Test Cedar Door").pay().pass_all();
    assert!(s.find(A, Hand, "Test Cedar Key").is_some());
    assert!(s.find(A, Hand, "Test Cedar Lock").is_some());
    assert_eq!(draws(&s), 2);
}

#[test]
fn no_targets_all_illegal_and_partially_illegal() {
    for count in 0..=2 {
        let mut sc = scene();
        let pup = sc.card(A, Battlefield, "Test Cedar Pup");
        sc.card(A, Battlefield, "Test Cedar Bell");
        sc.card(B, Hand, "Test Cedar Fall");
        let mut s = Script::new(sc.build());
        s.cast(SPELL);
        let mut picks = vec![];
        if count >= 1 {
            let index = s
                .options()
                .iter()
                .position(|o| {
                    *o == OptionDesc::Target {
                        target: Target::Object(pup),
                    }
                })
                .unwrap();
            picks.push(index);
            if count == 2 {
                picks.push(1 - index);
            }
        }
        s.respond(Response::Pick(picks)).pay();
        if count > 0 {
            s.pass()
                .cast("Test Cedar Fall")
                .target_object(pup)
                .pay()
                .pass_all();
        }
        s.pass_all();
        assert_eq!(draws(&s), usize::from(count == 2));
        assert_eq!(s.find(A, Hand, "Test Cedar Bell").is_some(), count == 2);
    }
}

#[test]
fn reject_different_owner_controller_and_zone_conditions() {
    for bad in [
        WIND.replace("Card.YouOwn", "Card.YouCtrl"),
        WIND.replace("Card.YouOwn", "Card.OppOwn"),
        WIND.replace("Destination$ Hand", "Destination$ Exile"),
        WIND.replace("RememberChanged$ True", "RememberChanged$ False"),
        WIND.replace("RememberChanged", "RememberTargets"),
        WIND.replace("RememberChanged", "RememberLKI"),
        WIND.replace(" | RememberChanged$ True", ""),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
