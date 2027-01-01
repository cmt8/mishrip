//! D-1219. See docs/rules-notes/d1219-exile-and-modify.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GUIDE: &str = "Test Coast Navigator";
const GIFT: &str = "Test Trail Ration";
const MAP: &str = "Name:Test Coastal Map\nManaCost:1\nTypes:Enchantment\n\
S:Mode$ Continuous | Affected$ Creature.IsCommander+YouOwn | AddTrigger$ Daybreak | Description$ Text.\n\
SVar:Daybreak:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Chart | TriggerDescription$ Text.\n\
SVar:Chart:DB$ Dig | DigNum$ 1 | DestinationZone$ Exile | ChangeNum$ All | RememberChanged$ True | SubAbility$ Grow\n\
SVar:Grow:DB$ Pump | NumAtt$ +X | SubAbility$ Visit\n\
SVar:X:Remembered$CardManaCost\n\
SVar:Visit:DB$ Effect | StaticAbilities$ Offer | RememberObjects$ RememberedCard | ExileOnMoved$ Exile | SubAbility$ Forget\n\
SVar:Offer:Mode$ Continuous | AffectedZone$ Exile | Affected$ Card.IsRemembered | MayPlay$ True | Description$ Text.\n\
SVar:Forget:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const FOX: &str =
    "Name:Test Coast Navigator\nManaCost:1 G\nTypes:Legendary Creature Fox\nPT:1/3\nOracle:";
const FOOD: &str = "Name:Test Trail Ration\nManaCost:1 W\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 4\nOracle:Text.";
const BOUNCE: &str = "Name:Test New Route\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature\nOracle:Text.";
fn advance(s: &mut Script, p: PlayerId, step: Step) {
    for _ in 0..80 {
        if s.st.turn.active == p && s.st.turn.step == step && s.kind() == ChoiceKind::Priority {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => {
                s.pass();
            }
            ChoiceKind::DeclareAttackers => {
                s.respond(Response::Pick(vec![]));
            }
            _ => panic!("{:?}", s.decision()),
        }
    }
    panic!("no {step:?}")
}
fn scene(owner: PlayerId, top: &str, paid: bool) -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[MAP, FOX, FOOD, BOUNCE], &[]),
        1219,
    );
    sc.turn(B, Step::End);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    let map = sc.card(owner, Battlefield, "Test Coastal Map");
    let fox = sc.commander(owner, Battlefield, GUIDE);
    sc.card(A, Library, top);
    if paid {
        sc.cards(A, Battlefield, &["Plains", "Forest"]);
    }
    sc.card(A, Hand, "Test New Route");
    let mut st = sc.build();
    st.objects.get_mut(&fox).unwrap().controller = A;
    let text = rules_text(st.card_def(map)).join(" ");
    assert!(
        text.contains("mana value") && text.contains("exile"),
        "{text}"
    );
    let mut s = Script::new(st);
    advance(&mut s, A, Step::Upkeep);
    assert_eq!(s.st.stack.len(), 1);
    (s, fox)
}

#[test]
fn cr_603_3a_trigger_controller_gets_the_card_and_fixed_bonus() {
    for owner in [A, B] {
        let (mut s, fox) = scene(owner, GIFT, true);
        s.pass_all();
        assert_eq!(chars(&s.st, fox).power, Some(3));
        let cut = s.events.len();
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            g.cast(GIFT).pay().pass_all();
            assert_eq!(chars(&g.st, fox).power, Some(3));
            assert_eq!(g.st.player(A).life, 44);
            advance(g, B, Step::Upkeep);
            assert_eq!(chars(&g.st, fox).power, Some(1));
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
        assert_eq!(&s.events[cut..], replay.events);
    }
}

#[test]
fn cr_113_7a_play_permission_after_bouncing_the_commander() {
    let (mut s, _) = scene(A, "Island", false);
    s.cast("Test New Route").target(GUIDE).pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
    s.pick("hand", |_, o| *o == OptionDesc::Decline);
    assert!(s.find(A, Hand, GUIDE).is_some());
    s.pass_all();
    let card = s.find(A, Exile, "Island").unwrap();
    let land = OptionDesc::PlayLand { card };
    assert!(!s.options().contains(&land));
    advance(&mut s, A, Step::PrecombatMain);
    s.pick("land", |_, o| o == &land);
    assert!(s.find(A, Battlefield, "Island").is_some());
}

#[test]
fn cr_601_2_permission_does_not_waive_mana() {
    let (mut s, fox) = scene(A, GIFT, false);
    s.pass_all();
    assert_eq!(chars(&s.st, fox).power, Some(3));
    assert!(!s.can_cast(GIFT));
}

#[test]
fn reject_group_exiles_and_unverified_reads() {
    for bad in [
        MAP.replace("DigNum$ 1", "DigNum$ 2"),
        MAP.replace("Remembered$CardManaCost", "Remembered$Other"),
        MAP.replace(" | RememberChanged$ True", ""),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
